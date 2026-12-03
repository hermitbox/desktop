//! Windows: can this PC run a WSL2 distribution, and if not, what stops it and who can fix it. A
//! WSL2 distribution is a small virtual machine, so it needs Windows' Host Compute Service
//! (`vmcompute`, from the Virtual Machine Platform feature, live only after a restart), a running
//! hypervisor, and virtualization turned on in the PC's firmware. `wsl.exe --import` reports any
//! of these missing as `HCS_E_SERVICE_NOT_AVAILABLE`; this module finds which, before importing,
//! from facts an ordinary user can read, and says what the app can turn on (with the one
//! administrator prompt it already asks for), when Windows must restart, and what only the person
//! can do. Not for running WSL itself: that is `wsl.rs`.
use serde::{Deserialize, Serialize};

/// Windows' Virtual Machine Platform feature, as `Win32_OptionalFeature.InstallState` reports it.
#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(from = "u32")]
pub enum Feature {
    Enabled,
    Disabled,
    #[default]
    Absent,
}

impl From<u32> for Feature {
    /// Win32_OptionalFeature's InstallState: 1 enabled, 2 disabled, 3 absent, 4 unknown.
    fn from(state: u32) -> Self {
        match state {
            1 => Feature::Enabled,
            2 => Feature::Disabled,
            _ => Feature::Absent,
        }
    }
}

/// What PROBE reads, with no administrator rights.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Facts {
    /// `wsl.exe --status` succeeds: WSL itself is installed.
    pub wsl: bool,
    /// The Virtual Machine Platform feature.
    pub vmp: Feature,
    /// The Host Compute Service (`vmcompute`) exists: the feature is live.
    pub hcs: bool,
    /// Windows is waiting for a restart to finish turning features on.
    pub restart: bool,
    /// A hypervisor is running (`Win32_ComputerSystem.HypervisorPresent`).
    pub hypervisor: bool,
    /// Virtualization is on in the firmware (`Win32_Processor.VirtualizationFirmwareEnabled`);
    /// Windows reports it only while no hypervisor runs.
    pub firmware: bool,
    /// `Win32_ComputerSystem`'s manufacturer and model.
    pub model: String,
    /// When Windows last started (`Win32_OperatingSystem.LastBootUpTime`), to tell a restart.
    pub boot: String,
}

impl Facts {
    /// This Windows itself runs in a virtual machine, whose host decides on nested virtualization.
    pub fn in_virtual_machine(&self) -> bool {
        const MODELS: &[&str] = &[
            "Virtual Machine",
            "VMware",
            "VirtualBox",
            "KVM",
            "QEMU",
            "Parallels",
            "Xen",
            "Google Compute Engine",
            "Amazon EC2",
        ];
        MODELS.iter().any(|m| self.model.contains(m))
    }
}

/// The PowerShell that reads `Facts` (all but `wsl`) as one line of JSON, as an ordinary user.
pub const PROBE: &str = r#"$ErrorActionPreference = 'SilentlyContinue'
$f = Get-CimInstance -ClassName Win32_OptionalFeature -Filter "Name='VirtualMachinePlatform'"
$cs = Get-CimInstance -ClassName Win32_ComputerSystem
$cpu = Get-CimInstance -ClassName Win32_Processor | Select-Object -First 1
$os = Get-CimInstance -ClassName Win32_OperatingSystem
$cbs = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending'
$wu = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired'
[pscustomobject]@{
  vmp = if ($f) { [int]$f.InstallState } else { 3 }
  hcs = [bool](Get-Service -Name vmcompute)
  restart = (Test-Path $cbs) -or (Test-Path $wu)
  hypervisor = [bool]$cs.HypervisorPresent
  firmware = [bool]$cpu.VirtualizationFirmwareEnabled
  model = "$($cs.Manufacturer) $($cs.Model)"
  boot = "$($os.LastBootUpTime.ToUniversalTime().ToString('o'))"
} | ConvertTo-Json -Compress"#;

/// Something the app turns on as an administrator, in one prompt.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    /// `wsl.exe --install --no-distribution`: WSL itself.
    Wsl,
    /// The Virtual Machine Platform feature, which gives WSL2 its virtual machine.
    Vmp,
    /// Windows' hypervisor at boot (`bcdedit /set hypervisorlaunchtype auto`), where something
    /// turned it off.
    Hypervisor,
}

impl Step {
    pub fn describe(self) -> &'static str {
        match self {
            Step::Wsl => "Windows Subsystem for Linux",
            Step::Vmp => "Virtual Machine Platform",
            Step::Hypervisor => "Windows' hypervisor at start-up",
        }
    }

    /// The administrator's command for this step, in PowerShell.
    fn command(self) -> &'static str {
        match self {
            Step::Wsl => "& \"$env:SystemRoot\\System32\\wsl.exe\" --install --no-distribution",
            Step::Vmp => {
                "& \"$env:SystemRoot\\System32\\dism.exe\" /online /enable-feature /featurename:VirtualMachinePlatform /all /norestart"
            }
            Step::Hypervisor => {
                "& \"$env:SystemRoot\\System32\\bcdedit.exe\" /set hypervisorlaunchtype auto"
            }
        }
    }
}

/// The steps as one script for one administrator prompt. Each runs whatever the one before it
/// said: DISM answers 3010 when the change waits for a restart, which is the expected answer.
pub fn elevated_script(steps: &[Step]) -> String {
    let mut script = String::from("$ErrorActionPreference = 'Continue'\n");
    for step in steps {
        script.push_str(step.command());
        script.push('\n');
    }
    script
}

/// A restart the app asked for: which steps it had turned on, and when Windows had last started.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Asked {
    pub steps: Vec<Step>,
    pub boot: String,
}

/// What stands between this PC and a WSL2 distribution.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Ready,
    /// The app can turn these on with one administrator prompt; a restart follows.
    Enable(Vec<Step>),
    /// Turned on and waiting for Windows to restart.
    Restart,
    /// Virtualization is off in the PC's firmware: only the person can change it.
    Firmware,
    /// This Windows is itself a virtual machine whose host gives it no virtualization.
    Nested,
    /// The app turned these on and restarted, and they still aren't live.
    DidNotTake(Vec<Step>),
}

/// The verdict from what Windows says now and the restart the app last asked for, if any.
pub fn diagnose(f: &Facts, asked: Option<&Asked>) -> Verdict {
    let mut wanted = Vec::new();
    if !f.wsl {
        wanted.push(Step::Wsl);
    }
    if !f.hcs && f.vmp != Feature::Enabled && !f.restart {
        wanted.push(Step::Vmp);
    }
    if f.hcs && !f.hypervisor && !f.restart && !f.in_virtual_machine() && f.firmware {
        wanted.push(Step::Hypervisor);
    }
    let ready = wanted.is_empty() && f.hcs && f.hypervisor;
    if !ready && asked.is_some_and(|a| a.boot == f.boot) {
        // Still the boot the app asked to restart from: nothing changes until Windows restarts.
        return Verdict::Restart;
    }
    if !wanted.is_empty() {
        if let Some(a) = asked
            && wanted.iter().all(|s| a.steps.contains(s))
        {
            return Verdict::DidNotTake(wanted);
        }
        return Verdict::Enable(wanted);
    }
    if !f.hcs || (f.restart && !f.hypervisor) {
        return Verdict::Restart;
    }
    if !f.hypervisor {
        return if f.in_virtual_machine() {
            Verdict::Nested
        } else {
            Verdict::Firmware
        };
    }
    Verdict::Ready
}

/// What follows an administrator prompt, from the probe taken right after it.
#[derive(Clone, Debug, PartialEq)]
pub enum Enabled {
    Ready,
    /// Nothing changed and nobody approved the prompt.
    Declined(Vec<Step>),
    /// Approved: what was turned on takes effect when Windows restarts.
    Restart,
}

/// Decides from the probe after enabling `steps`, and whether an administrator approved. A boot
/// option (`bcdedit`) and a feature can show no change until Windows restarts, so an approved
/// prompt with nothing changed asks for the restart rather than the prompt again.
pub fn after_enabling(steps: &[Step], now: &Verdict, approved: bool) -> Enabled {
    match now {
        Verdict::Ready => Enabled::Ready,
        Verdict::Enable(still) if !approved && still == steps => Enabled::Declined(still.clone()),
        _ => Enabled::Restart,
    }
}

/// What WSL prints when Windows hasn't finished turning on what WSL2 needs until it restarts, as
/// wsl.exe writes it: the Host Compute Service's error, Windows' "a required feature is not
/// installed", and 0x8007019e, the code wsl.exe gives while its optional component isn't enabled.
const RESTART_SAID: &[&str] = &[
    "HCS_E_SERVICE_NOT_AVAILABLE",
    "required feature is not installed",
    "0x8007019e",
];

/// WSL's words say Windows needs a restart to finish turning WSL2 on.
pub fn wants_restart(said: &str) -> bool {
    let said = said.to_lowercase();
    RESTART_SAID
        .iter()
        .any(|s| said.contains(&s.to_lowercase()))
}

/// Why sandboxes are off while WSL2 can't run here (isolation, by tier: a lower tier is no answer).
pub const TIERS_OFF: &str = "Sandboxes are off on this PC until then. Every hermitbox tier needs a Linux kernel: the process tier confines with Landlock and seccomp, the others with namespaces, gVisor or KVM. WSL1, which needs no virtualization, has no Linux kernel, so it would run sandboxes with none of that, and Hermitbox doesn't offer that. Meanwhile, hermitbox runs on any Linux machine you own: curl -fsSL https://hbx.sh | sh";

#[cfg(test)]
mod tests {
    use super::*;

    /// A Windows 11 PC as it is once WSL2 works (the windows-2025 runner's shape).
    fn working() -> Facts {
        Facts {
            wsl: true,
            vmp: Feature::Enabled,
            hcs: true,
            restart: false,
            hypervisor: true,
            firmware: false,
            model: "Micro-Star International Co., Ltd. MS-7D25".into(),
            boot: "2026-12-03T08:00:00.0000000Z".into(),
        }
    }

    #[test]
    fn wsl_saying_the_service_or_feature_is_missing_wants_a_restart() {
        assert!(wants_restart(
            "importing the distribution failed (exit code: 1): Wsl/Service/RegisterDistro/CreateVm/HCS/HCS_E_SERVICE_NOT_AVAILABLE"
        ));
        assert!(wants_restart(
            "WslRegisterDistribution failed with error: 0x8007019e. The Windows Subsystem for Linux optional component is not enabled."
        ));
        assert!(wants_restart("A required feature is not installed."));
        assert!(!wants_restart("Wsl/Service/E_ACCESSDENIED"));
    }

    #[test]
    fn a_working_pc_is_ready() {
        assert_eq!(diagnose(&working(), None), Verdict::Ready);
    }

    #[test]
    fn a_new_pc_turns_on_wsl_and_the_platform_in_one_prompt() {
        let f = Facts {
            wsl: false,
            vmp: Feature::Disabled,
            hcs: false,
            hypervisor: false,
            firmware: true,
            ..working()
        };
        assert_eq!(
            diagnose(&f, None),
            Verdict::Enable(vec![Step::Wsl, Step::Vmp])
        );
    }

    #[test]
    fn the_reported_failure_is_a_restart_not_a_retry() {
        // wsl --install --no-distribution ran, `wsl --status` answers, and the platform waits for
        // a restart: import then fails with HCS_E_SERVICE_NOT_AVAILABLE every time.
        let f = Facts {
            hcs: false,
            hypervisor: false,
            firmware: true,
            restart: true,
            vmp: Feature::Disabled,
            ..working()
        };
        assert_eq!(diagnose(&f, None), Verdict::Restart);
        let f = Facts {
            restart: false,
            vmp: Feature::Enabled,
            ..f
        };
        assert_eq!(diagnose(&f, None), Verdict::Restart);
    }

    #[test]
    fn until_windows_restarts_the_answer_stays_restart() {
        let f = Facts {
            hcs: false,
            hypervisor: false,
            vmp: Feature::Disabled,
            ..working()
        };
        let asked = Asked {
            steps: vec![Step::Vmp],
            boot: f.boot.clone(),
        };
        assert_eq!(diagnose(&f, Some(&asked)), Verdict::Restart);
    }

    #[test]
    fn after_the_restart_the_pc_is_ready_or_says_what_did_not_take() {
        let asked = Asked {
            steps: vec![Step::Vmp],
            boot: "2026-12-03T07:00:00.0000000Z".into(),
        };
        assert_eq!(diagnose(&working(), Some(&asked)), Verdict::Ready);
        let f = Facts {
            hcs: false,
            hypervisor: false,
            vmp: Feature::Disabled,
            ..working()
        };
        assert_eq!(
            diagnose(&f, Some(&asked)),
            Verdict::DidNotTake(vec![Step::Vmp])
        );
    }

    #[test]
    fn virtualization_off_in_firmware_is_the_persons_to_change() {
        let f = Facts {
            hypervisor: false,
            firmware: false,
            ..working()
        };
        assert_eq!(diagnose(&f, None), Verdict::Firmware);
    }

    #[test]
    fn a_virtual_machine_without_nested_virtualization_says_so() {
        let f = Facts {
            hypervisor: false,
            firmware: false,
            model: "Microsoft Corporation Virtual Machine".into(),
            ..working()
        };
        assert!(f.in_virtual_machine());
        assert_eq!(diagnose(&f, None), Verdict::Nested);
    }

    #[test]
    fn a_hypervisor_turned_off_at_boot_is_turned_back_on() {
        let f = Facts {
            hypervisor: false,
            firmware: true,
            ..working()
        };
        assert_eq!(diagnose(&f, None), Verdict::Enable(vec![Step::Hypervisor]));
    }

    #[test]
    fn an_approved_boot_option_waits_for_the_restart() {
        // bcdedit's change shows only after a restart: the probe right after it reads the same.
        let f = Facts {
            hypervisor: false,
            firmware: true,
            ..working()
        };
        let steps = vec![Step::Hypervisor];
        let now = diagnose(&f, None);
        assert_eq!(after_enabling(&steps, &now, true), Enabled::Restart);
        assert_eq!(
            after_enabling(&steps, &now, false),
            Enabled::Declined(steps.clone())
        );
        assert_eq!(
            after_enabling(&steps, &Verdict::Ready, false),
            Enabled::Ready
        );
    }

    #[test]
    fn the_probe_reads_as_facts() {
        let line = r#"{"vmp":2,"hcs":false,"restart":true,"hypervisor":false,"firmware":true,"model":"LENOVO 21AH","boot":"2026-12-03T08:00:00.0000000Z"}"#;
        let f: Facts = serde_json::from_str(line).unwrap();
        assert_eq!(f.vmp, Feature::Disabled);
        assert!(f.restart && f.firmware && !f.hcs && !f.wsl);
        assert!(PROBE.contains("ConvertTo-Json -Compress"));
    }

    #[test]
    fn one_prompt_runs_every_step() {
        let script = elevated_script(&[Step::Wsl, Step::Vmp]);
        assert!(script.contains("--install --no-distribution"));
        assert!(script.contains("/featurename:VirtualMachinePlatform"));
        assert!(script.contains("/norestart"));
        assert!(!script.contains("bcdedit"));
    }
}
