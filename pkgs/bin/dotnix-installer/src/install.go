package main

import (
	"bufio"
	"context"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strings"
	"syscall"
)

const (
	logPath    = "/tmp/dotnix-install.log"
	mountPoint = "/mnt"
	usersGroup = 100
)

const (
	stageRead = iota
	stageErase
	stageBuild
	stageBoot
	stageCount
)

var ansiCodes = regexp.MustCompile(`\x1b\[[0-9;?]*[a-zA-Z]|\x1b\][^\x07]*\x07`)

type extraFile struct{ source, target string }

type installJob struct {
	repo, work string
	user       string
	resume     bool
	host       host
	key        *hostKey
	yubikey    yubikey
	disks      []diskSpec
	devices    []string
	begin      func() bool
	stage      func(int)
	log        func(string)
}

func git(repo string, args ...string) error {
	out, err := exec.Command("git", append([]string{
		"-C", repo,
		"-c", "user.name=dotnix installer",
		"-c", "user.email=installer@localhost",
		"-c", "commit.gpgsign=false",
	}, args...)...).CombinedOutput()
	if err != nil {
		return fmt.Errorf("git %s: %s", args[0], lastError(string(out), err))
	}
	return nil
}

func resetRepo(repo, base string) error {
	if err := git(repo, "reset", "--hard", "--quiet", base); err != nil {
		return err
	}
	return git(repo, "clean", "-fdq")
}

func (j *installJob) commit(base string) error {
	if j.key == nil {
		if err := resetRepo(j.repo, base); err != nil {
			return err
		}
	}
	if err := git(j.repo, "reset", "--soft", "--quiet", base); err != nil {
		return err
	}
	dir := filepath.Join("modules", "hosts", j.host.name)
	if err := git(j.repo, "checkout", "--quiet", base, "--", ":(glob)"+dir+"/**/*.nix"); err != nil {
		return err
	}
	devices := map[string]string{}
	for i, d := range j.disks {
		devices[d.device] = j.devices[i]
	}
	if err := setDevices(filepath.Join(j.repo, dir), devices); err != nil {
		return err
	}
	if err := git(j.repo, "add", "--all"); err != nil {
		return err
	}
	if exec.Command("git", "-C", j.repo, "diff", "--cached", "--quiet").Run() == nil {
		return nil
	}
	return git(j.repo, "commit", "--quiet", "--message", j.host.name+": add host key and drives")
}

func chownTree(root string, uid, gid int) error {
	return filepath.WalkDir(root, func(path string, _ fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		return os.Lchown(path, uid, gid)
	})
}

func (j *installJob) stageFiles() ([]extraFile, error) {
	stage := filepath.Join(j.work, "stage")
	if err := os.RemoveAll(stage); err != nil {
		return nil, err
	}
	if err := os.MkdirAll(stage, 0o700); err != nil {
		return nil, err
	}
	var files []extraFile
	if j.key != nil {
		private := filepath.Join(stage, "host_key")
		if err := os.WriteFile(private, j.key.private, 0o600); err != nil {
			return nil, err
		}
		if err := os.WriteFile(private+".pub", j.key.public, 0o644); err != nil {
			return nil, err
		}
		files = append(files,
			extraFile{private, j.host.keyPath},
			extraFile{private + ".pub", j.host.keyPath + ".pub"})
	}
	if j.host.home == "" {
		return files, nil
	}
	home := filepath.Join(stage, "home")
	if err := os.MkdirAll(home, 0o700); err != nil {
		return nil, err
	}
	if out, err := exec.Command("cp", "-a", j.repo, filepath.Join(home, "dotnix")).CombinedOutput(); err != nil {
		return nil, fmt.Errorf("copy repo: %s", lastError(string(out), err))
	}
	if rel, ok := strings.CutPrefix(j.host.ageKeyFile, j.host.home+"/"); ok && len(j.yubikey.file) > 0 {
		file := filepath.Join(home, rel)
		if err := os.MkdirAll(filepath.Dir(file), 0o700); err != nil {
			return nil, err
		}
		if err := os.WriteFile(file, j.yubikey.file, 0o600); err != nil {
			return nil, err
		}
	}
	if err := chownTree(home, j.host.uid, usersGroup); err != nil {
		return nil, err
	}
	return append(files, extraFile{home, j.host.home}), nil
}

func (j *installJob) command(ctx context.Context, out io.Writer, onLine func(string), name string, args ...string) error {
	r, w, err := os.Pipe()
	if err != nil {
		return err
	}
	defer r.Close()
	cmd := exec.CommandContext(ctx, name, args...)
	cmd.Stdout, cmd.Stderr = w, w
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	cmd.Cancel = func() error { return syscall.Kill(-cmd.Process.Pid, syscall.SIGTERM) }
	err = cmd.Start()
	w.Close()
	if err != nil {
		return err
	}
	s := bufio.NewScanner(r)
	s.Buffer(nil, 1<<20)
	for s.Scan() {
		line := strings.TrimRight(ansiCodes.ReplaceAllString(s.Text(), ""), "\r ")
		fmt.Fprintln(out, line)
		if line == "" || strings.Contains(line, "Failed to copy xattrs") {
			continue
		}
		onLine(line)
		j.log(line)
	}
	if s.Err() != nil {
		_, _ = io.Copy(out, r)
	}
	return cmd.Wait()
}

func (j *installJob) run(ctx context.Context) error {
	defer os.RemoveAll(filepath.Join(j.work, "stage"))
	logFile, err := os.OpenFile(logPath, os.O_CREATE|os.O_TRUNC|os.O_WRONLY|syscall.O_NOFOLLOW, 0o600)
	if err != nil {
		return err
	}
	defer logFile.Close()

	if !j.resume {
		if err := j.prepare(ctx, logFile); err != nil {
			if ctx.Err() != nil {
				return ctx.Err()
			}
			return err
		}
	}
	files, err := j.stageFiles()
	if err != nil {
		return err
	}
	if !j.begin() {
		return context.Canceled
	}
	return j.write(context.WithoutCancel(ctx), logFile, files)
}

func (j *installJob) flake() string {
	return "git+file://" + j.repo + "#" + j.host.name
}

func (j *installJob) diskoArgs() []string {
	args := []string{"--root-mountpoint", mountPoint, "--flake", j.flake(), "--mode"}
	if j.resume {
		return append(args, "mount")
	}
	return append(args, "destroy,format,mount", "--yes-wipe-all-disks")
}

func (j *installJob) prepare(ctx context.Context, logFile io.Writer) error {
	j.stage(stageRead)
	quiet := func(string) {}
	h := loadHost(ctx, j.repo, j.host.name, j.user)
	if h.err != "" {
		return errors.New(h.err)
	}
	if err := checkDevices(h.disks, j.disks, j.devices); err != nil {
		return err
	}
	err := j.command(ctx, logFile, quiet, "nix", "--extra-experimental-features", "nix-command flakes", "eval", "--raw",
		"git+file://"+j.repo+"#nixosConfigurations."+j.host.name+".config.system.build.toplevel.drvPath")
	if err != nil {
		return errors.New("the host config has an error")
	}
	if err := j.command(ctx, logFile, quiet, "disko", append(j.diskoArgs(), "--dry-run")...); err != nil {
		return errors.New("the drive setup could not be built")
	}
	return nil
}

func (j *installJob) write(ctx context.Context, logFile io.Writer, files []extraFile) (err error) {
	quiet := func(string) {}
	step := func(name string, args ...string) error {
		if err := j.command(ctx, logFile, quiet, name, args...); err != nil {
			return fmt.Errorf("%s failed", name)
		}
		return nil
	}

	j.stage(stageErase)
	if err := os.MkdirAll(mountPoint, 0o755); err != nil {
		return err
	}
	mounted := func() bool { return exec.Command("mountpoint", "--quiet", mountPoint).Run() == nil }
	defer func() {
		if mounted() {
			err = errors.Join(err, step("umount", "--recursive", mountPoint))
		}
	}()
	if err := j.command(ctx, logFile, quiet, "env", append([]string{"DISKO_SKIP_SWAP=1", "disko"}, j.diskoArgs()...)...); err != nil {
		return errors.New("disko failed")
	}
	if !mounted() {
		return errors.New("disko did not mount the drives at " + mountPoint)
	}
	if j.host.nixSource != "" {
		source, target := filepath.Join(mountPoint, j.host.nixSource), filepath.Join(mountPoint, "nix")
		if err := errors.Join(os.MkdirAll(source, 0o755), os.MkdirAll(target, 0o755)); err != nil {
			return err
		}
		if err := step("mount", "--bind", source, target); err != nil {
			return err
		}
	}
	for _, f := range files {
		target := filepath.Join(mountPoint, f.target)
		if err := os.MkdirAll(filepath.Dir(target), 0o755); err != nil {
			return err
		}
		if err := step("cp", "--archive", "--no-target-directory", f.source, target); err != nil {
			return err
		}
	}

	j.stage(stageBuild)
	err = j.command(ctx, logFile, func(line string) {
		if strings.HasPrefix(line, "installing the boot loader") {
			j.stage(stageBoot)
		}
	}, "nixos-install", "--verbose", "--no-channel-copy", "--no-root-password", "--flake", j.flake(), "--root", mountPoint)
	if err != nil {
		return errors.New("nixos-install failed")
	}
	return nil
}
