# ADR-001: Migrate the Home Storage Server from TrueNAS to NixOS

| Field          | Value                                        |
| -------------- | -------------------------------------------- |
| **Status**     | Proposed                                     |
| **Date**       | 2026-05-24                                   |
| **Revised**    | 2026-12-29 (see Revision History)            |
| **Deciders**   | _TBD_                                        |
| **Supersedes** | N/A                                          |
| **Tags**       | infrastructure, storage, zfs, nixos, homelab |

## Context and Problem Statement

The home storage server runs TrueNAS Community Edition (formerly TrueNAS SCALE) on bare metal. It serves a single ZFS pool, `tank`, over SMB and NFS. The OS lives on a separate boot drive; the pool's disks hold only data. It also runs apps that must be kept, and the Kubernetes cluster mounts its NFS exports.

### Inventory (read from the server on 2026-12-16)

The server runs TrueNAS 25.10.7 with OpenZFS 2.3.9 and boots by UEFI.

| TrueNAS app         | Replacement on NixOS                                                                                         |
| ------------------- | ------------------------------------------------------------------------------------------------------------ |
| Garage 2.6.0        | `services.garage` (2.6.0), starting empty in a new `tank/garage` dataset. Existing objects are not migrated. |
| Garage web UI 1.1.0 | Same image under Podman, `garage.int.plexuz.xyz`                                                             |
| Nginx Proxy Manager | `services.nginx` with one Cloudflare DNS-01 certificate. The management UI is dropped.                       |
| Dozzle 11.5.0       | Dropped: most services no longer run in containers, and their logs are in the journal.                       |
| Scrutiny            | `services.scrutiny` (`scrutiny.plexuz.xyz`). Existing history is not migrated.                               |
| tftpd-hpa           | `tftpd` systemd service                                                                                      |
| Dragonify           | Dropped: it only connects TrueNAS app networks to each other                                                 |

Not migrated, because nothing uses them:

- Six NVMe-oF subsystems and their `tank/k8s/pvc-*` volumes, plus `tank/k8s/nvmeof`. The cluster has no matching CSI driver, storage class or persistent volume, and the target had no connected hosts.
- Proxy hosts for `netdata.int`, `zot.int` and `zot.fast`, whose containers no longer exist.
- `tank/.ix-virt`: no VMs or instances are defined.

The volumes stay on `tank` untouched until someone decides to delete them.

TrueNAS is an appliance: its configuration lives in a middleware database and web UI rather than in files that can be versioned, reviewed and rebuilt. NixOS offers the opposite model, where the whole system, including ZFS, Samba and NFS, is declared in code and reproducible.

The question is whether to move the server to NixOS while keeping `tank` intact, with no data loss and no change visible to clients beyond a planned outage.

### What changed since the first draft

Several facts behind the original technical choices are no longer true:

- **TrueNAS 27.0** was released on 2026-12-08, built on **OpenZFS 2.4** and Linux 6.18. The previous line, 25.10, uses OpenZFS 2.3.x. TrueNAS now ships one major release per year.
- **NixOS 26.11** (2026-12-03) is the current stable release, and its default `zfs` package is **OpenZFS 2.4.x**. The stable package now matches TrueNAS, so `zfs_unstable` is no longer needed. `nixos-unstable`, which this flake tracks for every host, also ships 2.4.x.
- nixpkgs **removed `zfs.latestCompatibleLinuxPackages`**. Configurations that reference it no longer evaluate.
- **Upstream OpenZFS on Linux still does not implement NFSv4 ACLs.** TrueNAS supports them through its own kernel and ZFS patches, and its SMB dataset presets use them. On upstream Linux ZFS, `acltype=nfsv4` behaves like `off`: the ACLs stay on disk but are ignored, and only mode bits apply.

## Decision Drivers

- **Data preservation**: `tank` is kept intact. The OS install does not touch its disks. At 17 TB, a full backup is not feasible.
- **Declarative configuration**: storage, shares and maintenance jobs live in version-controlled Nix code.
- **No hidden middleware**: upstream ZFS, Samba and NFS behaviour, without an appliance layer that rewrites manual changes.
- **Client parity**: existing SMB and NFS clients keep working with minimal or no client-side changes.
- **Downtime is acceptable**: a multi-hour planned outage is fine.
- **ZFS compatibility**: the NixOS ZFS version must be at least as new as the newest OpenZFS that has written to the pool (2.3.x from TrueNAS 25.10, 2.4 from TrueNAS 27).
- **Permission fidelity**: datasets that rely on TrueNAS's NFSv4 ACLs lose them on upstream Linux ZFS, so permissions must be deliberately re-created, not assumed to carry over.

## Considered Options

1. **Status quo**: keep running TrueNAS.
2. **Migrate to NixOS, preserve `tank` via clean export/import.**
3. **Migrate to NixOS, recreate `tank` from scratch and restore from backup.**
4. **Virtualize**: run TrueNAS in a VM on NixOS (or the reverse).

## Decision

**Option 2: migrate to NixOS on bare metal and keep `tank` through a clean ZFS export from TrueNAS and import into NixOS.**

The pool disks are not touched during the OS change. SMB and NFS are re-implemented declaratively with `services.samba` and `services.nfs.server`.

### Key Technical Choices

| Concern               | Decision                                                                                                                                                                                                        |
| --------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| NixOS channel         | `nixos-unstable`, shared with every other host in the flake. ZFS and kernel updates arrive continuously, so the assertion below is required.                                                                    |
| OpenZFS version       | Default `pkgs.zfs` (OpenZFS 2.4.x on `nixos-unstable`). A build-time assertion (below) stops any rebuild that would fall back to an older ZFS.                                                                  |
| Kernel                | Leave `boot.kernelPackages` at the default LTS kernel. Do not use `latestCompatibleLinuxPackages` (removed) or `linuxPackages_latest` (nixpkgs marks the ZFS module broken on kernels newer than ZFS supports). |
| Pool import           | `boot.zfs.extraPools = [ "tank" ]`.                                                                                                                                                                             |
| Host ID               | `networking.hostId` set to a fixed random 8-hex-digit value.                                                                                                                                                    |
| Device paths          | `boot.zfs.devNodes = "/dev/disk/by-id"` (the default).                                                                                                                                                          |
| Mountpoints           | Keep TrueNAS paths by setting `mountpoint=/mnt/tank` on `tank`. TrueNAS imports pools with an `/mnt` altroot, so without this the datasets mount at `/tank` on NixOS. `tank/ix-apps` gets `mountpoint=none`.    |
| ACLs                  | Convert every dataset with `acltype=nfsv4` to `acltype=posix xattr=sa aclmode=discard`, then re-apply ownership and permissions as POSIX mode bits and POSIX ACLs. Samba runs with POSIX ACL semantics.         |
| Pool feature upgrades | No `zpool upgrade tank` until the rollback window is closed.                                                                                                                                                    |
| SMB                   | `services.samba` (`settings`), declarative shares. Each user's folder under `tank/shares` is created as its own dataset at first login, as TrueNAS does.                                                        |
| NFS                   | `services.nfs.server` with explicit `exports` and fixed ports for the firewall.                                                                                                                                 |
| Discovery             | `services.samba-wsdd` (Windows) and `services.avahi` (mDNS).                                                                                                                                                    |
| Snapshots             | `services.sanoid`, replacing TrueNAS periodic snapshot tasks.                                                                                                                                                   |
| Apps                  | Kept on this host, replaced as listed in the inventory. No app data is migrated. `tank/ix-apps` stays untouched for rollback and is not mounted on NixOS.                                                       |
| Maintenance           | `services.zfs.autoScrub`, `services.zfs.trim`, and `services.zfs.zed` with Gotify notifications.                                                                                                                |
| UPS                   | `power.ups` NUT netclient monitoring `ups@rpi01.lan.plexuz.xyz` (`nut/password` secret).                                                                                                                        |
| Auto-deploy           | `services.comin` (GitHub `main`), kept disabled during cutover until the installer's commit with re-keyed secrets is pushed.                                                                                    |
| Boot drives           | NixOS takes both Kingston SSDs as a mirrored `rpool` (`ashift=12`) with a bootloader on each, installed via the `dotnix-installer` ISO (`magic`). This erases TrueNAS; going back means reinstalling it.        |
| Network               | `systemd-networkd` with the current static addresses: `bond1` 10.10.0.2/27, 192.168.20.2/24 and 192.168.10.19/24.                                                                                               |

ZFS baseline for the host module:

```nix
{ config, lib, ... }:
{
  boot.supportedFilesystems = [ "zfs" ];
  boot.zfs.extraPools = [ "tank" ];
  networking.hostId = "xxxxxxxx"; # head -c4 /dev/urandom | od -A none -t x4

  # Refuse to build a system whose ZFS is older than what last wrote to tank.
  # TrueNAS 25.10 last wrote with 2.3; 2.4 also covers the pool once NixOS has written to it.
  assertions = [{
    assertion = lib.versionAtLeast config.boot.zfs.package.version "2.4";
    message = "tank requires OpenZFS >= 2.4; refusing to build with an older ZFS.";
  }];
}
```

### Pre-Migration Requirements (Hard Gates)

> Optional before starting (not a gate): copy the ~200 GB of irreplaceable data (`tank/media/immich`, `tank/shares`, `tank/k8s/zipline`, `tank/media/paperless`).

All gates below must be satisfied before `tank` is exported. Failing any gate stops the migration.

#### Pre-flight (before downtime)

1. **Pool health**: `zpool status -v tank` reports `ONLINE` with zero read, write and checksum errors.
2. **Scrub**: completed within the last 30 days with zero errors.
3. **Disks**: SMART data reviewed for every pool member, with no pre-failure indicators.
4. **Encryption keys** (if any): exported per dataset, stored in two independent places, and verified with an unload/load cycle. TrueNAS configuration backups no longer contain pool keys (the `pool_keys` option is ignored as of TrueNAS 26), so the config file is not a key backup.
5. **TrueNAS config**: configuration file downloaded, including secrets.
6. **Version and dataset record**: record the TrueNAS version, `zfs version`, `zpool get all tank | grep feature@`, `zpool get altroot tank`, `zfs list -r -o name,mountpoint tank`, and `zfs get -r -o name,property,value,source mountpoint tank`. Recording the full tree captures original `tank/shares/*` dataset names and any local child mountpoints for rollback. Do not upgrade TrueNAS or click **Upgrade Pool** between this record and the migration.
7. **ACL inventory**: `zfs get -r -t filesystem acltype,aclmode,xattr tank`. For each `nfsv4` dataset, save its ACL (`nfs4xdr_getfacl <path>`) and write down the POSIX owner, group, mode and any `setfacl` entries that will replace it.
8. **Share and network inventory**: every SMB share and NFS export (path, users, options) is written into the NixOS configuration, and all four NIC `PermanentMACAddress` values in `network.nix` are verified against the running TrueNAS host.
9. **Host activated, secrets populated, and build verified**:
   - Rename `modules/hosts/_jotunheim` to `modules/hosts/jotunheim` (the `_` prefix excludes it from `scanPath` and `.sops.yaml`).
   - Add `garage/adminToken`, `cloudflare/dnsToken`, `gotify/zedToken` and `samba/usernameMap` to `modules/hosts/jotunheim/secrets.sops.yaml` (encrypted to your user/YubiKey keys; `magic` adds `system_jotunheim` and re-keys both `secrets.sops.yaml` files during installation).
   - Verify `nix build .#nixosConfigurations.jotunheim.config.system.build.toplevel` evaluates and builds cleanly, and push to `main` (or expose the repo URL to `magic --repo`).
   - Have the YubiKey at hand for `magic` to unlock and re-key secrets.
10. **Users**: share accounts are declared under neutral names in `modules/hosts/jotunheim/users/shares.nix`: krezh (UID 1000), `share1` (1001) and `share2` (1002), matching the current UIDs. The real login names appear only in the `samba/usernameMap` secret, one `<account> = <login name>` line each. Have each user's SMB password ready, because Samba passwords are not declarative.
11. **Apps**: the inventory above is still current, and losing the contents of the `cnpg` and `xilo` buckets is accepted. The S3 key ID and secret used by each client are at hand so they can be imported again.
12. **Installer ISO**: build and flash `.#images.x86_64-linux.installer` (`dotnix-installer`), which includes OpenZFS 2.4.x, `disko`, and `magic`.

#### Cutover freeze (start of downtime)

13. **System dataset** moved off `tank` to `boot-pool` (System → Advanced Settings → Storage).
14. **Clients and services stopped**: stop/drain Kubernetes workloads holding NFS mounts (`media`, `kopia`, `k8s`) so they do not hang or hit stale handles across the cutover, then stop TrueNAS SMB, NFS, apps, and any replication tasks.
15. **Rollback anchor**: take recursive snapshot `zfs snapshot -r tank@final-before-nixos`.

Installing NixOS erases the TrueNAS boot mirror. Keep the configuration file from gate 5 and a TrueNAS 25.10.7 installer off the server.

### Migration Procedure (Summary)

1. Satisfy all pre-flight gates (1–12), then run the cutover freeze (13–15).
2. `zpool export tank` on TrueNAS; confirm with `zpool list`.
3. Shut down TrueNAS cleanly.
4. **Dry-run import from the `dotnix-installer` live ISO, before running `magic`:**
   - `zfs version` reports 2.4.x. If ZFS is not available on the ISO, stop; do not install on faith.
   - `zpool import` lists `tank` as `ONLINE`, with no "unsupported feature" status.
   - `zpool import -o readonly=on -N tank`, then `zpool status -v tank` and `zfs list -r tank` match the records from gate 6.
   - `zpool export tank`.

   If any check fails, stop here. TrueNAS is still bootable and nothing has been written.

5. **Install NixOS with `magic`:**
   - Run `magic` (add `--repo <url>` if installing from a non-`main` branch or local server).
   - Select `jotunheim`, then unlock with the YubiKey: `magic` generates `/etc/ssh/ssh_host_ed25519_key`, adds `system_jotunheim` to `.sops.yaml`, re-keys `modules/hosts/jotunheim/secrets.sops.yaml` and `modules/users/krezh/sops/secrets.sops.yaml`, stages `/home/krezh/.config/sops/age/keys.txt`, and commits the changes in `/home/krezh/dotnix`.
   - Select both Kingston SSDs (`50026B77834EF632` and `50026B77834EE7DD`) for `ssd1`/`ssd2`; verify the review screen confirms all `tank` drives are untouched. TrueNAS is gone from this point on.
   - When `magic` finishes (it already unmounts `/mnt`), press **`q`** (**quit to shell, not Enter/restart**).
   - Still in the live shell, configure `tank` and export both pools before rebooting:
     - `zpool import -N tank`
     - `zfs set mountpoint=/mnt/tank tank`
     - `zfs set mountpoint=none tank/ix-apps`
     - `zfs create -u tank/garage`
     - `zpool export tank`
     - `zpool export rpool` (`magic` unmounts `/mnt` but does not export ZFS pools; without this export first boot fails because `forceImportRoot = false` refuses a pool last used by the installer).
   - Reboot and remove the installer drive.
6. Verify first boot imports `tank` (`zpool status -v tank` and `zfs list -r tank`). Push the commit waiting in `~/dotnix` to GitHub before pulling updates or enabling `services.comin`, because GitHub `main` does not yet have `system_jotunheim` in its secrets.
7. Check that `/mnt/tank` and `/mnt/tank/garage` are mounted; Garage refuses to start if its dataset is not. Then set up the empty Garage: assign and apply a layout, create the `cnpg` and `xilo` buckets, import the existing access keys with `garage key import`, and allow them on their buckets. Take a fresh CNPG base backup straight away, because the old ones are not carried over.
8. Take `zfs snapshot -r tank@pre-acl-conversion`. For each `nfsv4` dataset, run `zfs set acltype=posix xattr=sa aclmode=discard tank/<dataset>` and re-apply the ownership and permissions recorded in gate 7 (`chown`, `chmod`, `setfacl`).
   - About 1,450 files under `tank/shares` are owned by root and reachable only through NFSv4 ACLs, so ownership must be reset. Before anyone connects, use `zfs rename` to rename each user's dataset to its account name (`tank/shares/krezh`, `tank/shares/share1`), then run `chown -R 1000:1000 /mnt/tank/shares/krezh` and `chown -R 1001:1001 /mnt/tank/shares/share1`.
   - Run `chmod 0711 /mnt/tank/shares` so users can reach their own folder, and set each user's folder to `0700` (matching `createShareFolder` in `shares.nix`). Today's ACLs let every SMB user into every folder; after this, each user reaches only their own.
   - `share2` has no folder yet. Samba creates it at first login.
   - Set SMB passwords with `smbpasswd -a` for `krezh`, `share1` and `share2`. Users keep logging in with their current names.
9. `zpool scrub tank` and wait for it to finish with zero errors.
10. Verify from clients: SMB from Windows/macOS and NFS from Linux, including a write test by every user who needs access. Restart/verify the cluster's NFS mounts (`media`, `kopia`, `k8s`). Verify `s3.fast` and `s3.int` with a CI cache read/write and a CNPG backup, check `garage.int.plexuz.xyz` and `scrutiny.plexuz.xyz`, check NUT UPS monitoring (`upsc ups@rpi01.lan.plexuz.xyz`), and trigger a ZED test notification in Gotify.
11. Once the `~/dotnix` commit is pushed and verified, re-enable `services.comin`. After a soak period with no reason to roll back, mark this ADR **Accepted**, which closes the rollback window. Only then consider `zpool upgrade tank`.

### Rollback Plan

The rollback window is open from the export until this ADR is marked Accepted.

1. `zpool export tank` on NixOS.
2. Reinstall **the same TrueNAS version** recorded in gate 6, not a newer one, and restore the configuration file from gate 5.
3. Import `tank` in the TrueNAS UI.
4. Roll every dataset back to `@final-before-nixos`. Because `zfs rollback` is not recursive across child datasets and `-r` is needed to drop newer snapshots (`@pre-acl-conversion`, Sanoid), loop over every snapshot:
   ```sh
   for snap in $(zfs list -H -t snapshot -o name | grep '@final-before-nixos$'); do
     zfs rollback -r "$snap"
   done
   ```
   This restores file data and the original NFSv4 ACLs, and discards anything written on NixOS, so copy new data off first.
5. Undo dataset changes that `zfs rollback` does not revert:
   - Rename `tank/shares/krezh` and `tank/shares/share1` back to the original names recorded in gate 6 (`zfs rename`).
   - Destroy newly created datasets (`tank/garage`, and `tank/shares/share2` if created) after copying off any new data (`zfs destroy -r`).
   - Restore the dataset properties recorded in gates 6 and 7 (`acltype`, `aclmode`, `xattr`, `mountpoint`). For mountpoints that means `zfs inherit mountpoint tank`, `zfs set mountpoint=/.ix-apps tank/ix-apps`, and any other local child mountpoints recorded in gate 6.
6. If the pool is unrecoverable on both systems, recreate it, restore the optional ~200 GB backup if taken, and download the media again.

Never run `zpool upgrade tank` while the window is open: it can enable features the original TrueNAS version cannot import.

There is no full backup. That is accepted because the install only writes to the two boot SSDs, the first import is read-only, and `tank@final-before-nixos` covers the later permission changes.

## Consequences

### Positive

- The whole server configuration (ZFS, shares, snapshots, scrubs) is code that can be reviewed, versioned and rebuilt.
- Upstream ZFS, Samba and NFS tooling, with no middleware abstractions.
- OS upgrades are atomic and can be rolled back through NixOS generations; the ZFS version assertion stops an incompatible rebuild before it can boot.
- No more middleware overwriting manual changes.

### Negative

- No web UI for shares, snapshots, replication or alerts; all of it moves to CLI or Nix code.
- Every change is a rebuild.
- The TrueNAS app catalogue and the Nginx Proxy Manager UI are lost; apps and proxy hosts become Nix code. S3 is unavailable during the cutover.
- NFSv4 ACLs are lost. Permissions become POSIX mode bits and POSIX ACLs, which are less expressive; Windows clients that edit permissions in Explorer get a mapped-down result.
- Alerting moves to ZED with Gotify. Gotify runs in the Kubernetes cluster, so alerts are lost while the cluster is down.
- Keeping the kernel and ZFS compatible becomes your job on every flake update.
- Features TrueNAS keeps adding (such as the built-in S3 object service and WebShare in 27) are forgone.
- A one-time data-at-risk window, and ZFS administration skills become mandatory.

### Neutral

- Snapshot scheduling moves from TrueNAS periodic tasks to Sanoid: functionally equivalent, configured differently.
- Future replication moves from TrueNAS replication tasks to `syncoid` or similar.
- Clients see no change in share names or paths, provided the NixOS Samba and NFS configuration mirrors the existing layout.

## Rejected Alternatives

### Option 1: Status quo

Rejected because the goal is declarative, reproducible configuration, which an appliance with a middleware database cannot provide.

### Option 3: Recreate `tank` and restore from backup

Rejected because preserving the pool in place is lower risk than a full backup-and-restore cycle. The ZFS version requirement is now met by the default `pkgs.zfs`, and the ACL conversion is needed either way, so recreating the pool avoids neither. Export and import keeps the snapshot history, dataset properties and pool layout. A full backup of 17 TB is also not feasible, which rules this option out.

### Option 4: Virtualize one OS on the other

Rejected for added complexity without offsetting benefit. TrueNAS in a VM with HBA passthrough keeps the UI but adds a hypervisor layer purely to avoid committing to one OS. NixOS in a VM on TrueNAS inverts the problem and does not deliver declarative control of storage.

## Open Questions / Follow-ups

- After the rollback window closes, delete `tank/ix-apps`, and the unused `tank/k8s/pvc-*`, `tank/k8s/nvmeof` and `tank/.ix-virt` datasets?
- TrueNAS runs a daily SMART short test from cron. `smartd` is enabled but has no test schedule.
- Snapshot retention: TrueNAS takes one recursive snapshot a day and keeps it for a week. Sanoid is set to 24 hourly, 30 daily and 3 monthly; confirm that is wanted.
- Metrics backend: Prometheus with `node_exporter` and a ZFS exporter, in addition to ZED alerts?
- Does any dataset need permissions richer than POSIX ACLs can express? If so, revisit this decision for that use case.
- Confirm `sharenfs` and `sharesmb` are `off` on all datasets so ZFS does not publish shares alongside the NixOS configuration. TrueNAS normally manages shares in its middleware rather than through these properties.
- Replacements for TrueNAS UI features if they are missed: snapshot browsing, a web file browser.

## Revision History

- **2026-05-24**: Initial proposal.
- **2026-12-16**: Updated for TrueNAS 27.0 (OpenZFS 2.4) and NixOS 26.11. The default `pkgs.zfs` replaces `zfs_unstable`; the removed `latestCompatibleLinuxPackages` is dropped; a ZFS version assertion is added; ACL conversion becomes a decision and a hard gate; a live-ISO dry-run import is added before installation; the rollback plan gains a pool-upgrade freeze and property restore; notes that TrueNAS config backups no longer carry pool keys; resolves the mountpoint question; removes assumptions about other hosts and tooling the decider has not confirmed.
- **2026-12-16**: Aligned with the flake and the running server: the channel is `nixos-unstable` instead of 26.11 stable; TrueNAS apps (Garage, Nginx Proxy Manager) are brought into scope with a decision, a hard gate and follow-ups, correcting the earlier statement that none were in use.
- **2026-12-16**: Added the server inventory. Apps stay on this host, the boot mirror is split to preserve rollback, ZED alerts go to Gotify, and the static network and `tank/k8s` export are included. Added gates for secrets, the boot split and users.
- **2026-12-16**: Share users declared with their existing UIDs. The ACL step now resets ownership of root-owned share files and covers SMB passwords.
- **2026-12-16**: Garage starts empty in `tank/garage` instead of reusing the TrueNAS app dataset.
- **2026-12-16**: NixOS uses both boot SSDs as a mirror. Keeping a bootable TrueNAS drive is dropped, because this is a one-way move; rollback means reinstalling TrueNAS.
- **2026-12-16**: The full backup gate is dropped: 17 TB is not feasible to copy, and the install does not touch `tank`. Copying the irreplaceable data is optional.
- **2026-12-16**: Share folders are created at first login and follow the Unix account. Accounts use neutral names; real login names are kept in a secret.
- **2026-12-16**: Boot layout tested in a VM. It boots with both SSDs and with either one alone, provided `rpool` is exported before the first reboot; that step is added.
- **2026-12-29**: Switched installation to the custom `dotnix-installer` ISO (`magic`) with YubiKey-driven host key generation and re-keying; split hard gates into pre-flight vs cutover freeze (moving the optional 200 GB backup out of the gates); fixed rollback plan for non-recursive `zfs rollback -r`, dataset renames, and newly created datasets; added k8s NFS mount drain; documented NUT, `comin` (disabled until installer commit is pushed), `scrutiny.plexuz.xyz`, and aligned share permissions to `0700`.

## References

- TrueNAS 27 release announcement: <https://www.truenas.com/blog/truenas-27-make-your-storage-do-more/>
- TrueNAS 26 version notes (OpenZFS 2.4, `pool_keys` deprecation): <https://www.truenas.com/docs/scale/26/gettingstarted/versionnotes/>
- OpenZFS 2.4.0 release: <https://github.com/openzfs/zfs/releases/tag/zfs-2.4.0>
- OpenZFS docs, ACLs and extended attributes: <https://openzfs.github.io/openzfs-docs/Basic%20Concepts/Datasets/ACLs.html>
- TrueNAS forum, how NFSv4 ACLs work on TrueNAS Linux: <https://forums.truenas.com/t/how-are-nfsv4-acls-working-on-linux/60532>
- NixOS Discourse, `latestCompatibleLinuxPackages` deprecation: <https://discourse.nixos.org/t/zfs-latestcompatiblelinuxpackages-is-deprecated/52540>
- NixOS package search, `zfs`: <https://search.nixos.org/packages?show=zfs>
- OpenZFS NixOS documentation: <https://openzfs.github.io/openzfs-docs/Getting%20Started/NixOS/index.html>
- NixOS Wiki, ZFS: <https://wiki.nixos.org/wiki/ZFS>
