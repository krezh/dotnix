def text():
    return machine.succeed("tmux capture-pane -p -t m")


def wait(wanted, timeout=600):
    end = time.time() + timeout
    while time.time() < end:
        shown = text()
        if wanted in shown:
            return shown
        if "Install stopped" in shown or "could not be updated" in shown:
            print(shown)
            print(machine.execute("tail -60 /tmp/dotnix-install.log")[1])
            raise Exception(f"the installer stopped while waiting for {wanted!r}")
        time.sleep(0.3)
    print(text())
    raise Exception(f"timed out waiting for {wanted!r}")


def keys(*names):
    for name in names:
        machine.succeed(f"tmux send-keys -t m {name}")
        time.sleep(0.15)


def unlock():
    wait("YubiKey PIN")
    keys("000000", "Enter")
    wait("Wrong PIN. 2 tries left")
    keys("123456", "Enter")
    wait("You can unplug the YubiKey")
    keys("Enter")


def drives():
    shown = wait('Which drive should be "main"?')
    assert "set in config" not in shown
    order = sorted(["DISKA", "DISKB", "DISKC"], key=shown.find)
    keys(*(["Down"] * order.index("DISKB")), "Enter")
    shown = wait('Which drive should be "secondary"?')
    assert "used for main" in shown and "set in config" in shown
    keys("Enter")
    shown = wait("EVERYTHING ON THESE DRIVES WILL BE ERASED")
    assert shown.find("DISKB") < shown.find("DISKA")
    assert "DISKC" not in shown and "1 other drive won't be touched" in shown


machine.wait_for_unit("multi-user.target")
machine.wait_for_unit("web.service")
machine.succeed("mkfs.ext4 -L KEEP /dev/disk/by-id/virtio-DISKC && udevadm settle")
untouched = machine.succeed("sha256sum < /dev/disk/by-id/virtio-DISKC")
machine.succeed(
    f"cp -r {BOX} /srv/box && chmod -R u+w /srv/box && cd /srv/box"
    " && git init -q -b main && git add -A && nix flake lock && git add -A"
    " && git -c user.name=t -c user.email=t@t commit -qm init"
)

machine.succeed("printf 'set -g status off\\nset -s escape-time 0\\n' > /etc/tmux-test.conf")
machine.succeed(
    "tmux -f /etc/tmux-test.conf new -d -x 80 -y 24 -s m"
    " 'su nixos -c \"magic --repo file:///srv/box --check http://localhost:8000\"; echo EXITED; sleep 9999'"
)

with subtest("pick the host and unlock the secrets"):
    if "► other" in wait("Test box"):
        keys("Down")
    wait("ESP 300M, root 3800M, home (rest)")
    keys("Enter")
    wait("Plug in your YubiKey")
    machine.succeed(
        "mount -t tmpfs none /sys/bus/usb/devices && mkdir /sys/bus/usb/devices/1-1"
        " && echo 1050 > /sys/bus/usb/devices/1-1/idVendor"
    )
    unlock()

with subtest("cancelling before the erase leaves the drives alone"):
    drives()
    keys("wrong", "Enter")
    wait("That doesn't match")
    keys(*(["BSpace"] * 5), "testbox", "Enter")
    wait("Installing testbox")
    keys("q")
    wait("Which host do you want to install?")
    machine.fail("blkid /dev/disk/by-id/virtio-DISKA")
    machine.fail("blkid /dev/disk/by-id/virtio-DISKB")

with subtest("a failed install can be tried again"):
    keys("Enter")
    unlock()
    drives()
    keys("testbox", "Enter")
    wait("Writing to the drives")
    machine.wait_until_succeeds("tmux capture-pane -p -t m | grep -F 'Install stopped'", 900)
    shown = text()
    print(shown)
    print(machine.execute("tail -40 /tmp/dotnix-install.log")[1])
    assert "simulated download failure" in shown and "already downloaded are kept" in shown
    machine.fail("mountpoint -q /mnt")
    keys("r")
    machine.wait_until_fails("tmux capture-pane -p -t m | grep -F 'Install stopped'", 30)
    wait("testbox is installed", 1200)
    machine.fail("mountpoint -q /mnt")

with subtest("nothing is left behind"):
    live_paths = machine.succeed("nix path-info --all").split()
    keys("q")
    wait("EXITED")
    machine.fail("ls -d /run/dotnix-installer-*")
    assert untouched == machine.succeed("sha256sum < /dev/disk/by-id/virtio-DISKC")
    machine.succeed("sync")
    machine.shutdown()

folder = machine.state_dir
new = create_machine(
    name="installed",
    start_command=" ".join(
        [
            f"{QEMU} -cpu max -m 2048",
            f"-drive if=pflash,format=raw,unit=0,readonly=on,file={FIRMWARE}",
            f"-drive file={folder}/empty1.qcow2,id=d1,if=none -device virtio-blk-pci,drive=d1,bootindex=1,serial=DISKB",
            f"-drive file={folder}/empty0.qcow2,id=d0,if=none -device virtio-blk-pci,drive=d0,serial=DISKA",
        ]
    ),
)
driver.machines_qemu.append(new)

with subtest("the new system starts and opens its secrets"):
    new.start()
    new.wait_for_unit("multi-user.target")
    assert new.succeed("hostname").strip() == "testbox"
    assert new.succeed("cat /run/secrets/note") == "hello from the vm"
    assert "$6$saltsalt$" in new.succeed("grep ^krezh: /etc/shadow")
    assert new.succeed("findmnt -no FSTYPE /").strip() == ("tmpfs" if PERSIST else "ext4")
    key = ("/persist" if PERSIST else "") + "/etc/ssh/ssh_host_ed25519_key"
    assert new.succeed(f"stat -Lc '%a %U' {key}").strip() == "600 root"

with subtest("the home folder and the repository are right"):
    assert new.succeed("stat -c '%a %U:%G' /home/krezh").strip() == "700 krezh:users"
    assert new.succeed("find /home/krezh ! -user krezh").strip() == ""
    for disk in ["DISKA", "DISKB"]:
        new.succeed(
            f"grep -F 'device = \"/dev/disk/by-id/virtio-{disk}\";' /home/krezh/dotnix/modules/hosts/testbox/disk.nix"
        )
    new.succeed("grep -F 'system_testbox age1' /home/krezh/dotnix/.sops.yaml")

with subtest("the store is complete and was built on the drive"):
    new.succeed("test -e /nix/kept")
    installed = new.succeed("readlink -f /run/current-system").strip()
    assert installed not in live_paths, "the system was built in the live store"
    assert new.succeed("stat -c '%a %U:%G' /nix/store").strip() == "1775 root:nixbld"
    new.succeed("nix-store --query --requisites /run/current-system | xargs nix-store --check-validity")
    new.succeed("nix-store --verify --check-contents")
