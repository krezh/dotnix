use super::*;

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_owned).collect()
}

fn names(group: &ServiceGroup) -> Vec<&str> {
    group.units.iter().map(|unit| unit.name.as_str()).collect()
}

#[test]
fn groups_dry_activate_units_by_action() {
    let groups = service_impact(&lines(
        "would stop the following units: accounts-daemon.service, polkit.service\n\
             would NOT stop the following changed units: molt@0-1.service\n\
             would reload the following units: dbus-broker.service\n\
             would restart the following units: home-manager-krezh.service\n\
             would start the following units: accounts-daemon.service, polkit.service",
    ));
    let actions = groups.iter().map(|group| group.action).collect::<Vec<_>>();
    assert_eq!(
        actions,
        [
            ServiceAction::Restart,
            ServiceAction::Start,
            ServiceAction::Stop,
            ServiceAction::Reload,
            ServiceAction::LeftRunning,
        ]
    );
    assert_eq!(names(&groups[0]), ["home-manager-krezh.service"]);
    assert_eq!(
        names(&groups[1]),
        ["accounts-daemon.service", "polkit.service"]
    );
    assert_eq!(names(&groups[4]), ["molt@0-1.service"]);
    assert_eq!(groups[3].units[0].display_name(), "dbus-broker");
}

#[test]
fn merges_repeated_actions_without_duplicates() {
    let groups = service_impact(&lines(
        "would restart the following units: sshd.service, tailscaled.service\n\
             would restart systemd\n\
             would restart the following units: sshd.service, nginx.service",
    ));
    assert_eq!(groups.len(), 1);
    assert_eq!(
        names(&groups[0]),
        [
            "sshd.service",
            "tailscaled.service",
            "systemd",
            "nginx.service"
        ]
    );
}

#[test]
fn marks_user_units() {
    let groups = service_impact(&lines(
        "would restart the following user units: pipewire.service\n\
             would restart the following units: sshd.service",
    ));
    assert_eq!(
        groups[0].units,
        [
            ServiceUnit {
                name: "pipewire.service".to_owned(),
                user: true,
            },
            ServiceUnit {
                name: "sshd.service".to_owned(),
                user: false,
            },
        ]
    );
}

#[test]
fn ignores_lines_without_units() {
    let groups = service_impact(&lines(
        "Not checking switch inhibitors (action = dry-activate)\n\
             would activate the configuration...\n\
             sops-install-secrets: Imported /etc/ssh/ssh_host_ed25519_key as age key\n\
             would start the following units:\n\
             would reload the following things: a.service",
    ));
    assert!(groups.is_empty());
    assert_eq!(
        service_line("would start the following units: socket.socket"),
        Some((
            ServiceAction::Start,
            vec![ServiceUnit {
                name: "socket.socket".to_owned(),
                user: false,
            }]
        ))
    );
}
