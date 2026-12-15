#![allow(non_snake_case, non_camel_case_types, dead_code)]
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod appearance;
mod click_pattern;
mod personal;
mod rhythm;
mod tester;
use click_pattern::{PatternSampler, TimingPattern};
mod hooks;
mod lifecycle;
mod native;
#[cfg(test)]
mod preview;
mod safety;
mod setup;
mod timing;
mod tray;
mod updates;
use native::*;
use std::{
    cell::RefCell,
    collections::BTreeSet,
    fs,
    path::PathBuf,
    sync::{mpsc, Arc, Condvar, Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};
#[cfg(test)]
static TEXT_WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[cfg(test)]
static UI_TEST_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq)]
struct RecordedClick {
    DelayMs: u64,
    X: i32,
    Y: i32,
    Button: usize,
}

#[derive(Clone, Debug, PartialEq)]
struct Profile {
    Rhythm: rhythm::Options,
    Name: String,
    Hours: u64,
    Minutes: u64,
    Seconds: u64,
    Millis: u64,
    Button: usize,
    Double: bool,
    Repeat: u64,
    DurationSeconds: u64,
    FocusEnabled: bool,
    FocusExe: String,
    FocusLabel: String,
    Fixed: bool,
    X: i32,
    Y: i32,
    Keys: Vec<u32>,
    Held: bool,
    Random: bool,
    TimingPattern: TimingPattern,
    TimingMemory: f64,
    MinCps: f64,
    MaxCps: f64,
    Ramp: bool,
    StartCps: f64,
    RampSeconds: f64,
    Recording: Vec<RecordedClick>,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            Rhythm: rhythm::Options::default(),
            Name: "Default".into(),
            Hours: 0,
            Minutes: 0,
            Seconds: 0,
            Millis: 100,
            Button: 0,
            Double: false,
            Repeat: 0,
            DurationSeconds: 0,
            FocusEnabled: false,
            FocusExe: String::new(),
            FocusLabel: String::new(),
            Fixed: false,
            X: 0,
            Y: 0,
            Keys: vec![4],
            Held: false,
            Random: false,
            TimingPattern: TimingPattern::Independent,
            TimingMemory: 0.8,
            MinCps: 8.0,
            MaxCps: 12.0,
            Ramp: false,
            StartCps: 2.0,
            RampSeconds: 3.0,
            Recording: vec![],
        }
    }
}
impl Profile {
    fn IntervalMs(&self) -> Option<u64> {
        self.Hours
            .checked_mul(3_600_000)?
            .checked_add(self.Minutes.checked_mul(60_000)?)?
            .checked_add(self.Seconds.checked_mul(1_000)?)?
            .checked_add(self.Millis)
    }
    fn Validate(&self) -> Result<(), String> {
        self.Rhythm.Validate()?;
        if self.TimingPattern == TimingPattern::Personal
            && (self.Rhythm.Training.len() < 20 || self.Rhythm.Validation.len() < 20)
        {
            return Err("Personal rhythm needs separate training and validation runs with at least 20 intervals each.".into());
        }
        if !self.TimingMemory.is_finite() || !(0.0..=0.95).contains(&self.TimingMemory) {
            return Err("Timing smoothness must be between 0 and 95 percent.".into());
        }
        if self.DurationSeconds > 86400 || (self.DurationSeconds > 0 && self.Repeat > 0) {
            return Err("Choose one stop condition, with a duration of at most 24 hours.".into());
        }
        if self.FocusEnabled && !std::path::Path::new(&self.FocusExe).is_absolute() {
            return Err("Choose an application for focus monitoring.".into());
        }
        if self.Name.trim().is_empty() || self.Name.len() > 120 {
            return Err("Profile name must be 1–120 bytes.".into());
        }
        let Ms = self.IntervalMs().ok_or("The interval is too large.")?;
        if Ms == 0 || Ms > 86_400_000 {
            return Err("Set an interval from 1 millisecond to 24 hours.".into());
        }
        if self.Button > 4 {
            return Err("Choose a valid mouse button.".into());
        }
        for Cps in [self.MinCps, self.MaxCps, self.StartCps] {
            if !Cps.is_finite() || !(0.01..=1000.0).contains(&Cps) {
                return Err("CPS must be between 0.01 and 1000.".into());
            }
        }
        if self.MinCps > self.MaxCps {
            return Err("Minimum CPS cannot exceed maximum CPS.".into());
        }
        if !self.RampSeconds.is_finite() || !(0.01..=3600.0).contains(&self.RampSeconds) {
            return Err("Ramp duration must be 0.01–3600 seconds.".into());
        }
        let Target = if self.Random
            && self.TimingPattern == TimingPattern::Personal
            && self.Rhythm.PersonalScale
        {
            self.Rhythm.PersonalTargetCps
        } else if self.Random {
            self.MinCps
        } else {
            1000.0 / Ms as f64
        };
        if self.Ramp && self.StartCps > Target {
            return Err(
                "Ramp starting CPS must not exceed the target CPS (or random minimum).".into(),
            );
        }
        if self.Random && self.TimingPattern == TimingPattern::Personal && self.Rhythm.PersonalScale
        {
            personal::Model::New(self)?;
        }
        if self.Keys.is_empty() || self.Keys.iter().any(|K| *K == 0 || *K > 254 || *K == 123) {
            return Err("Choose a hotkey. F12 is reserved for emergency stop.".into());
        }
        Ok(())
    }
    fn Delay(&self, Elapsed: f64, Unit: f64) -> Duration {
        let Target = if self.Random
            && self.TimingPattern == TimingPattern::Personal
            && self.Rhythm.PersonalScale
        {
            self.Rhythm.PersonalTargetCps
        } else if self.Random {
            self.MinCps + (self.MaxCps - self.MinCps) * Unit.clamp(0.0, 1.0)
        } else {
            1000.0 / self.IntervalMs().unwrap_or(100).max(1) as f64
        };
        let Cps = if self.Ramp {
            self.StartCps + (Target - self.StartCps) * (Elapsed / self.RampSeconds).clamp(0.0, 1.0)
        } else {
            Target
        };
        Duration::from_secs_f64((1.0 / Cps).max(0.001))
    }
}

fn Encode(Profiles: &[Profile], Selected: usize) -> String {
    let mut Text = format!("PulseClick 5\nselected {Selected}\n");
    for P in Profiles {
        let Name = P
            .Name
            .as_bytes()
            .iter()
            .map(|B| format!("{B:02x}"))
            .collect::<String>();
        let Keys = P
            .Keys
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        Text.push_str(&format!(
            "profile {Name} {} {} {} {} {} {} {} {} {} {} {Keys} {} {} {} {} {} {} {} {} {} {} {} {} {}\n",
            P.Hours,
            P.Minutes,
            P.Seconds,
            P.Millis,
            P.Button,
            P.Double as u8,
            P.Repeat,
            P.Fixed as u8,
            P.X,
            P.Y,
            P.Held as u8,
            P.Random as u8,
            P.MinCps,
            P.MaxCps,
            P.Ramp as u8,
            P.StartCps,
            P.RampSeconds,
            P.DurationSeconds,
            P.FocusEnabled as u8,
            Hex(&P.FocusExe),
            Hex(&P.FocusLabel),
            P.TimingPattern as u8,
            P.TimingMemory
        ));
        for C in &P.Recording {
            Text.push_str(&format!(
                "click {} {} {} {}\n",
                C.DelayMs, C.X, C.Y, C.Button
            ));
        }
        Text.push_str(&format!("rhythm {}\n", Hex(&P.Rhythm.Encode())));
    }
    Text
}
fn Hex(Text: &str) -> String {
    if Text.is_empty() {
        return "-".into();
    }
    Text.as_bytes().iter().map(|B| format!("{B:02x}")).collect()
}
fn Unhex(Text: &str) -> Option<String> {
    if Text == "-" {
        return Some(String::new());
    }
    let Bytes = (0..Text.len())
        .step_by(2)
        .map(|I| {
            Text.get(I..I + 2)
                .and_then(|S| u8::from_str_radix(S, 16).ok())
        })
        .collect::<Option<Vec<_>>>()?;
    String::from_utf8(Bytes).ok()
}
fn Decode(Text: &str) -> Result<(Vec<Profile>, usize), String> {
    let ParseError =
        || "The profile file is invalid. Your existing file has been left intact.".to_string();
    let mut Lines = Text.lines();
    let Version = Lines.next();
    if !matches!(
        Version,
        Some("PulseClick 1" | "PulseClick 2" | "PulseClick 3" | "PulseClick 4" | "PulseClick 5")
    ) {
        return Err(ParseError());
    }
    let Selected = Lines
        .next()
        .and_then(|L| L.strip_prefix("selected "))
        .and_then(|L| L.parse::<usize>().ok())
        .ok_or_else(ParseError)?;
    let mut Profiles: Vec<Profile> = vec![];
    let mut RhythmSeen = Vec::new();
    for Line in Lines {
        let F: Vec<_> = Line.split_whitespace().collect();
        if F.first() == Some(&"profile")
            && F.len()
                == if matches!(
                    Version,
                    Some("PulseClick 3" | "PulseClick 4" | "PulseClick 5")
                ) {
                    26
                } else if Version == Some("PulseClick 2") {
                    24
                } else {
                    20
                }
        {
            let NameBytes = (0..F[1].len())
                .step_by(2)
                .map(|I| {
                    F[1].get(I..I + 2)
                        .and_then(|S| u8::from_str_radix(S, 16).ok())
                })
                .collect::<Option<Vec<_>>>()
                .ok_or_else(ParseError)?;
            let N = |I: usize| F[I].parse::<u64>().map_err(|_| ParseError());
            let B = |I: usize| match F[I] {
                "0" => Ok(false),
                "1" => Ok(true),
                _ => Err(ParseError()),
            };
            let D = |I: usize| F[I].parse::<f64>().map_err(|_| ParseError());
            let P = Profile {
                Rhythm: rhythm::Options::default(),
                Name: String::from_utf8(NameBytes).map_err(|_| ParseError())?,
                Hours: N(2)?,
                Minutes: N(3)?,
                Seconds: N(4)?,
                Millis: N(5)?,
                Button: usize::try_from(N(6)?).map_err(|_| ParseError())?,
                Double: B(7)?,
                Repeat: N(8)?,
                Fixed: B(9)?,
                X: F[10].parse().map_err(|_| ParseError())?,
                Y: F[11].parse().map_err(|_| ParseError())?,
                Keys: F[12]
                    .split(',')
                    .map(str::parse::<u32>)
                    .collect::<Result<_, _>>()
                    .map_err(|_| ParseError())?,
                Held: B(13)?,
                Random: B(14)?,
                TimingPattern: if F.len() == 26 {
                    match F[24] {
                        "0" => TimingPattern::Independent,
                        "1" => TimingPattern::Correlated,
                        "2" => TimingPattern::Bell,
                        "3" => TimingPattern::Drift,
                        "4" => TimingPattern::Motor,
                        "5" => TimingPattern::Personal,
                        _ => return Err(ParseError()),
                    }
                } else {
                    TimingPattern::Independent
                },
                TimingMemory: if F.len() == 26 { D(25)? } else { 0.8 },
                MinCps: D(15)?,
                MaxCps: D(16)?,
                Ramp: B(17)?,
                StartCps: D(18)?,
                RampSeconds: D(19)?,
                DurationSeconds: if F.len() >= 24 { N(20)? } else { 0 },
                FocusEnabled: F.len() >= 24 && B(21)?,
                FocusExe: if F.len() >= 24 {
                    Unhex(F[22]).ok_or_else(ParseError)?
                } else {
                    String::new()
                },
                FocusLabel: if F.len() >= 24 {
                    Unhex(F[23]).ok_or_else(ParseError)?
                } else {
                    String::new()
                },
                Recording: vec![],
            };
            if P.TimingPattern != TimingPattern::Personal {
                P.Validate()?;
            }
            Profiles.push(P);
            RhythmSeen.push(false);
        } else if F.first() == Some(&"rhythm")
            && F.len() == 2
            && matches!(Version, Some("PulseClick 4" | "PulseClick 5"))
        {
            let Seen = RhythmSeen.last_mut().ok_or_else(ParseError)?;
            if *Seen {
                return Err(ParseError());
            }
            *Seen = true;
            let P = Profiles.last_mut().ok_or_else(ParseError)?;
            P.Rhythm = rhythm::Options::DecodeVersion(
                &Unhex(F[1]).ok_or_else(ParseError)?,
                Version == Some("PulseClick 5"),
            )?;
        } else if F.first() == Some(&"click") && F.len() == 5 {
            let P = Profiles.last_mut().ok_or_else(ParseError)?;
            let C = RecordedClick {
                DelayMs: F[1].parse().map_err(|_| ParseError())?,
                X: F[2].parse().map_err(|_| ParseError())?,
                Y: F[3].parse().map_err(|_| ParseError())?,
                Button: F[4].parse().map_err(|_| ParseError())?,
            };
            if C.Button > 4 || C.DelayMs > 86_400_000 || P.Recording.len() >= 100_000 {
                return Err(ParseError());
            }
            P.Recording.push(C);
        } else {
            return Err(ParseError());
        }
        if Profiles.len() > 200 {
            return Err(ParseError());
        }
    }
    if Profiles.is_empty() || Selected >= Profiles.len() {
        return Err(ParseError());
    }
    if Version == Some("PulseClick 5") && RhythmSeen.iter().any(|Seen| !Seen) {
        return Err(ParseError());
    }
    for P in &Profiles {
        P.Validate()?;
    }
    Ok((Profiles, Selected))
}
fn DataPath() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into()))
        .join("PulseClick")
        .join("profiles.txt")
}
fn Save(Profiles: &[Profile], Selected: usize) -> Result<(), String> {
    let Path = DataPath();
    let Previous = fs::read_to_string(&Path)
        .ok()
        .and_then(|T| match T.lines().next() {
            Some("PulseClick 1") => Some(1),
            Some("PulseClick 2") => Some(2),
            Some("PulseClick 3") => Some(3),
            Some("PulseClick 4") => Some(4),
            _ => None,
        });
    if let Some(Version) = Previous {
        let Backup = Path.with_file_name(format!("profiles-v{Version}-backup.txt"));
        if !Backup.exists() {
            fs::copy(&Path, Backup)
                .map_err(|E| format!("Could not back up existing profiles: {E}"))?;
        }
    }
    WriteSettings(&DataPath(), &Encode(Profiles, Selected))
}
fn WriteSettings(Path: &std::path::Path, Text: &str) -> Result<(), String> {
    fs::create_dir_all(Path.parent().ok_or("No settings directory.")?)
        .map_err(|E| E.to_string())?;
    let Temp = Path.with_extension("tmp");
    fs::write(&Temp, Text).map_err(|E| format!("Could not save settings: {E}"))?;
    unsafe {
        if MoveFileExW(
            Wide(Temp.as_os_str().to_string_lossy().as_ref()).as_ptr(),
            Wide(Path.as_os_str().to_string_lossy().as_ref()).as_ptr(),
            9,
        ) == 0
        {
            return Err("Could not replace the settings file. Check folder permissions.".into());
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum ViewMode {
    #[default]
    Simple,
    Advanced,
}
impl ViewMode {
    fn Parse(Text: &str) -> Self {
        if Text.trim() == "advanced" {
            Self::Advanced
        } else {
            Self::Simple
        }
    }
    fn Text(self) -> &'static str {
        match self {
            Self::Simple => "simple",
            Self::Advanced => "advanced",
        }
    }
}

struct ControlLayout {
    Handle: HWND,
    Id: i32,
    X: i32,
    Y: i32,
    W: i32,
    H: i32,
}
impl ControlLayout {
    fn RectFor(&self, View: ViewMode) -> Option<(i32, i32, i32, i32)> {
        let Simple = View == ViewMode::Simple;
        if self.Id == ADVANCED_SUMMARY {
            return Simple.then_some((self.X, self.Y, self.W, self.H));
        }
        let mut Y = self.Y;
        if self.Id == VIEW {
            Y = if Simple { 490 } else { 752 };
        } else if self.Id == STATUS {
            Y = if Simple { 444 } else { 706 };
        } else if self.Id == STATS {
            Y = if Simple { 420 } else { 682 };
        } else if matches!(self.Id, START | STOP) {
            Y = if Simple { 378 } else { 640 };
        } else if self.X == 544 {
            return Some((self.X, 14, 1, if Simple { 394 } else { 616 }));
        } else if Simple && self.X < 540 && self.Y >= 326 {
            return None;
        }
        if self.Id == REPEAT {
            return None;
        }
        if Simple && self.X >= 564 && self.Y >= 432 {
            return None;
        }
        Some((self.X, Y, self.W, self.H))
    }
}

#[derive(Clone, Debug)]
struct KeyEvent {
    Key: u32,
    Down: bool,
    Pressed: Vec<u32>,
    Position: POINT,
    At: Instant,
}
static EVENTS: OnceLock<mpsc::Sender<KeyEvent>> = OnceLock::new();
static PRESSED: OnceLock<Mutex<BTreeSet<u32>>> = OnceLock::new();
static EMERGENCY: OnceLock<Arc<Gate>> = OnceLock::new();
static WAKE_WINDOW: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static INPUT_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const INPUT_READY: u32 = 0x8000 + 96;
fn NotifyInput() {
    use std::sync::atomic::Ordering;
    let Window = WAKE_WINDOW.load(Ordering::Acquire);
    if Window != 0 && !INPUT_PENDING.swap(true, Ordering::AcqRel) {
        unsafe {
            PostMessageW(Window, INPUT_READY, 0, 0);
        }
    }
}
unsafe fn InputEvent(Key: u32, Down: bool, Position: POINT) {
    if let Some(Lock) = PRESSED.get() {
        if let Ok(mut Set) = Lock.lock() {
            let Changed = if Down {
                Set.insert(Key)
            } else {
                Set.remove(&Key)
            };
            if Changed {
                if let Some(Tx) = EVENTS.get() {
                    let _ = Tx.send(KeyEvent {
                        Key,
                        Down,
                        Pressed: Set.iter().copied().collect(),
                        Position,
                        At: Instant::now(),
                    });
                    NotifyInput();
                }
            }
        }
    }
}
fn IsModifier(Key: u32) -> bool {
    matches!(Key,16..=18|91|92|160..=165)
}
fn KeyName(Key: u32) -> String {
    match Key {
        1 => "Mouse 1".into(),
        2 => "Mouse 2".into(),
        4 => "Mouse 3 (middle)".into(),
        5 => "Mouse 4".into(),
        6 => "Mouse 5".into(),
        160 => "Left Shift".into(),
        161 => "Right Shift".into(),
        162 => "Left Ctrl".into(),
        163 => "Right Ctrl".into(),
        164 => "Left Alt".into(),
        165 => "Right Alt".into(),
        91 => "Left Win".into(),
        92 => "Right Win".into(),
        _ => unsafe {
            let mut Buffer = [0u16; 64];
            let Scan = MapVirtualKeyW(Key, 0);
            let Extended = if matches!(Key, 33..=40 | 45 | 46 | 111 | 144) {
                1 << 24
            } else {
                0
            };
            let Count = GetKeyNameTextW(((Scan << 16) | Extended) as i32, Buffer.as_mut_ptr(), 64);
            if Count > 0 {
                String::from_utf16_lossy(&Buffer[..Count as usize])
            } else {
                format!("Key {Key}")
            }
        },
    }
}
fn BindingName(Keys: &[u32]) -> String {
    Keys.iter()
        .map(|K| KeyName(*K))
        .collect::<Vec<_>>()
        .join(" + ")
}
fn Matches(Keys: &[u32], Pressed: &[u32]) -> bool {
    Keys.iter().all(|K| Pressed.contains(K))
}

#[derive(Debug, PartialEq)]
enum Activation {
    None,
    Start,
    Stop,
}
fn ActivationFor(
    Keys: &[u32],
    E: &KeyEvent,
    Held: bool,
    Active: bool,
    _Playback: bool,
    Armed: &mut bool,
) -> Activation {
    if !Matches(Keys, &E.Pressed) {
        *Armed = true;
        if Held && Active {
            return Activation::Stop;
        }
    } else if E.Down && *Armed && Keys.contains(&E.Key) {
        *Armed = false;
        if Active {
            if !Held {
                return Activation::Stop;
            }
        } else {
            return Activation::Start;
        }
    }
    Activation::None
}

struct Gate {
    Epoch: Mutex<u64>,
    Wake: Condvar,
    Event: isize,
}
impl Gate {
    fn New(Epoch: u64) -> Self {
        Self {
            Epoch: Mutex::new(Epoch),
            Wake: Condvar::new(),
            Event: unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) },
        }
    }
    fn Arm(&self, Epoch: u64) -> Result<bool, String> {
        let E = self.Epoch.lock().unwrap_or_else(|P| P.into_inner());
        if *E != Epoch {
            return Ok(false);
        }
        if self.Event == 0 || unsafe { ResetEvent(self.Event) } == 0 {
            return Err("The cancellation event could not be prepared.".into());
        }
        Ok(true)
    }
    fn Cancel(&self) -> u64 {
        let mut E = self.Epoch.lock().unwrap_or_else(|P| P.into_inner());
        *E = E.wrapping_add(1);
        self.Wake.notify_all();
        if self.Event != 0 {
            unsafe {
                SetEvent(self.Event);
            }
        }
        *E
    }
    fn Wait(&self, Epoch: u64, Delay: Duration) -> bool {
        let E = self.Epoch.lock().unwrap_or_else(|P| P.into_inner());
        let (E, _) = self
            .Wake
            .wait_timeout_while(E, Delay, |E| *E == Epoch)
            .unwrap_or_else(|P| P.into_inner());
        *E == Epoch
    }
    fn Current(&self, Epoch: u64) -> bool {
        *self.Epoch.lock().unwrap_or_else(|P| P.into_inner()) == Epoch
    }
}
impl Drop for Gate {
    fn drop(&mut self) {
        if self.Event != 0 {
            unsafe {
                CloseHandle(self.Event);
            }
        }
    }
}
#[derive(Clone)]
struct Job {
    Profile: Profile,
    Playback: bool,
    Epoch: u64,
}
enum EngineEvent {
    Count(u64, u64),
    Rate(u64, u64, f64),
    Finished(u64),
    DurationReached(u64),
    Failed(u64, String),
}
fn RandomUnit(State: &mut u64) -> f64 {
    *State ^= *State << 13;
    *State ^= *State >> 7;
    *State ^= *State << 17;
    (*State >> 11) as f64 / ((1u64 << 53) as f64)
}
fn RunJob<F: FnMut(usize, Option<(i32, i32)>) -> Result<(), String>>(
    Job: &Job,
    Gate: &Gate,
    Tx: &mpsc::Sender<EngineEvent>,
    Click: F,
) {
    RunJobControlled(Job, Gate, Tx, Click, safety::CanClick);
}
fn RunJobControlled<
    F: FnMut(usize, Option<(i32, i32)>) -> Result<(), String>,
    A: FnMut() -> bool,
>(
    Job: &Job,
    Gate: &Gate,
    Tx: &mpsc::Sender<EngineEvent>,
    mut Click: F,
    Allows: A,
) {
    RunJobCore(Job, Gate, Tx, |B, P, _| Click(B, P), Allows);
}
fn RunJobCore<
    F: FnMut(usize, Option<(i32, i32)>, Duration) -> Result<(), String>,
    A: FnMut() -> bool,
>(
    Job: &Job,
    Gate: &Gate,
    Tx: &mpsc::Sender<EngineEvent>,
    mut Click: F,
    mut Allows: A,
) {
    let P = &Job.Profile;
    match Gate.Arm(Job.Epoch) {
        Ok(true) => {}
        Ok(false) => {
            let _ = Tx.send(EngineEvent::Finished(Job.Epoch));
            NotifyInput();
            return;
        }
        Err(E) => {
            let _ = Tx.send(EngineEvent::Failed(Job.Epoch, E));
            NotifyInput();
            return;
        }
    }
    let Started = Instant::now();
    let StopAt = (P.DurationSeconds > 0).then(|| Started + Duration::from_secs(P.DurationSeconds));
    let mut Count = 0u64;
    let mut Seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|D| D.as_nanos() as u64)
        .unwrap_or(7)
        | 1;
    let mut Fail = None;
    let Timer = match timing::PreciseWaiter::New() {
        Ok(T) => T,
        Err(E) => {
            let _ = Tx.send(EngineEvent::Failed(Job.Epoch, E));
            return;
        }
    };
    let mut Deadline = Started;
    let mut Emitted = 0u64;
    let mut RateWindow = Started;
    let mut RateClicks = 0u64;
    let mut LastProgress = Started;
    let mut PatternState = PatternSampler::default();
    let mut RhythmState = match rhythm::State::New(P) {
        Ok(S) => S,
        Err(E) => {
            let _ = Tx.send(EngineEvent::Failed(Job.Epoch, E));
            return;
        }
    };
    'Run: loop {
        if !Gate.Current(Job.Epoch) || StopAt.is_some_and(|At| Instant::now() >= At) || !Allows() {
            break;
        }
        if Job.Playback {
            for C in &P.Recording {
                Deadline = Instant::now() + Duration::from_millis(C.DelayMs);
                if let Some(At) = StopAt {
                    Deadline = Deadline.min(At);
                }
                match Timer.WaitUntil(Gate, Job.Epoch, Deadline) {
                    Ok(true) => {}
                    Ok(false) => break 'Run,
                    Err(E) => {
                        Fail = Some(E);
                        break 'Run;
                    }
                }
                if !Gate.Current(Job.Epoch)
                    || StopAt.is_some_and(|At| Instant::now() >= At)
                    || !Allows()
                {
                    break 'Run;
                }
                if let Err(Error) = Click(C.Button, Some((C.X, C.Y)), Duration::ZERO) {
                    Fail = Some(Error);
                    break 'Run;
                }
                Emitted = Emitted.saturating_add(1);
                RateClicks += 1;
                let Elapsed = RateWindow.elapsed().as_secs_f64();
                if Elapsed >= 0.5 {
                    let _ = Tx.send(EngineEvent::Rate(
                        Job.Epoch,
                        Emitted,
                        RateClicks as f64 / Elapsed,
                    ));
                    RateWindow = Instant::now();
                    RateClicks = 0;
                    NotifyInput();
                }
            }
        } else {
            for _ in 0..if P.Double { 2 } else { 1 } {
                // CPS is individual down/up click pairs, including in double mode.
                // Keep absolute deadlines so input delivery time does not accumulate.
                let Now = Instant::now();
                let Base = P.Delay(
                    Now.duration_since(Started).as_secs_f64(),
                    if P.Random {
                        PatternState.Next(P.TimingPattern, P.TimingMemory, &mut Seed)
                    } else {
                        0.5
                    },
                );
                let (Period, Hold) = RhythmState.Delay(
                    P,
                    Base,
                    Now.duration_since(Started).as_secs_f64(),
                    &mut Seed,
                );
                Deadline = timing::NextDeadline(Deadline, Now, Period);
                if let Some(At) = StopAt {
                    Deadline = Deadline.min(At);
                }
                match Timer.WaitUntil(Gate, Job.Epoch, Deadline) {
                    Ok(true) => {}
                    Ok(false) => break 'Run,
                    Err(E) => {
                        Fail = Some(E);
                        break 'Run;
                    }
                }
                // Never hold a cancellation lock during SendInput: Windows may be
                // waiting on a global hook. One final complete down/up pair may race stop.
                if !Gate.Current(Job.Epoch)
                    || StopAt.is_some_and(|At| Instant::now() >= At)
                    || !Allows()
                {
                    break 'Run;
                }
                let Hold = StopAt.map_or(Hold, |At| {
                    Hold.min(At.saturating_duration_since(Instant::now()))
                });
                if let Err(Error) = Click(
                    P.Button,
                    if P.Fixed { Some((P.X, P.Y)) } else { None },
                    Hold,
                ) {
                    Fail = Some(Error);
                    break 'Run;
                }
                Emitted = Emitted.saturating_add(1);
                RateClicks += 1;
                let Elapsed = RateWindow.elapsed().as_secs_f64();
                if Elapsed >= 0.5 {
                    let _ = Tx.send(EngineEvent::Rate(
                        Job.Epoch,
                        Emitted,
                        RateClicks as f64 / Elapsed,
                    ));
                    RateWindow = Instant::now();
                    RateClicks = 0;
                }
            }
        }
        Count = Count.saturating_add(1);
        if LastProgress.elapsed() >= Duration::from_millis(250) {
            let _ = Tx.send(EngineEvent::Count(Job.Epoch, Count));
            NotifyInput();
            LastProgress = Instant::now();
        }
        if P.Repeat > 0 && Count >= P.Repeat {
            break;
        }
    }
    let _ = Tx.send(EngineEvent::Count(Job.Epoch, Count));
    if Emitted > 0 {
        let _ = Tx.send(EngineEvent::Rate(
            Job.Epoch,
            Emitted,
            Emitted as f64 / Started.elapsed().as_secs_f64().max(0.001),
        ));
    }
    if let Some(Error) = Fail {
        let _ = Tx.send(EngineEvent::Failed(Job.Epoch, Error));
    } else if StopAt.is_some_and(|At| Instant::now() >= At) && Gate.Current(Job.Epoch) {
        let _ = Tx.send(EngineEvent::DurationReached(Job.Epoch));
    } else {
        let _ = Tx.send(EngineEvent::Finished(Job.Epoch));
    }
    NotifyInput();
}

const HOUR: i32 = 101;
const MINUTE: i32 = 102;
const SECOND: i32 = 103;
const MILLI: i32 = 104;
const BUTTON: i32 = 105;
const KIND: i32 = 106;
const REPEAT: i32 = 107;
const TIMES: i32 = 108;
const FIXED: i32 = 109;
const POSX: i32 = 110;
const POSY: i32 = 111;
const PICK: i32 = 112;
const BIND: i32 = 113;
const MODE: i32 = 114;
const RANDOM: i32 = 115;
const MINCPS: i32 = 116;
const MAXCPS: i32 = 117;
const RAMP: i32 = 118;
const STARTCPS: i32 = 119;
const RAMPSEC: i32 = 120;
const START: i32 = 121;
const STOP: i32 = 122;
const RECORD: i32 = 123;
const PLAY: i32 = 124;
const LIST: i32 = 125;
const NAME: i32 = 126;
const SAVE: i32 = 127;
const NEW: i32 = 128;
const COPY: i32 = 129;
const DELETE: i32 = 130;
const STATUS: i32 = 131;
const RECINFO: i32 = 132;
const VIEW: i32 = 133;
const ADVANCED_SUMMARY: i32 = 134;
const VIEW_HELP: i32 = 135;
const SETTINGS: i32 = 136;
const DURATION: i32 = 137;
const FOCUS: i32 = 138;
const APPLICATION: i32 = 139;
const REFRESH: i32 = 140;
const EFFECTIVE: i32 = 141;
const STATS: i32 = 142;
const STOP_KIND: i32 = 143;
const TIMING_PATTERN: i32 = 144;
const TIMING_MEMORY: i32 = 145;
const TESTER: i32 = 146;

struct App {
    PendingPlayback: bool,
    SafetyRevision: u64,
    IgnoreInputsBefore: Instant,
    InputAvailable: bool,
    FocusChoices: Vec<(String, String)>,
    Preferences: lifecycle::Preferences,
    Tray: Option<tray::Tray>,
    Updates: Option<updates::Client>,
    UpdateStaged: bool,
    NextUpdateCheck: Instant,
    View: ViewMode,
    Controls: RefCell<Vec<ControlLayout>>,
    Window: HWND,
    Font: isize,
    Heading: isize,
    Small: isize,
    Brush: isize,
    InputBrush: isize,
    Profiles: Vec<Profile>,
    Selected: usize,
    Keys: Vec<u32>,
    Input: mpsc::Receiver<KeyEvent>,
    Engine: mpsc::Receiver<EngineEvent>,
    Jobs: mpsc::Sender<Job>,
    Gate: Arc<Gate>,
    Worker: Option<thread::JoinHandle<()>>,
    Active: bool,
    Playback: bool,
    Epoch: u64,
    Count: u64,
    Emitted: u64,
    MeasuredCps: f64,
    Binding: Option<Instant>,
    BindingModifiers: Vec<u32>,
    Picking: Option<Instant>,
    Recording: Option<Instant>,
    LastRecord: Instant,
    Recorded: Vec<RecordedClick>,
    Armed: bool,
    LoadFailed: bool,
}
impl App {
    unsafe fn Control(
        &self,
        Class: &str,
        Text: &str,
        Id: i32,
        X: i32,
        Y: i32,
        W: i32,
        H: i32,
        Style: u32,
    ) -> HWND {
        let Handle = CreateWindowExW(
            if Class == "EDIT" || Class == "LISTBOX" {
                0x200
            } else {
                0
            },
            Wide(Class).as_ptr(),
            Wide(Text).as_ptr(),
            0x50010000 | Style | if Class == "STATIC" { 0x80 } else { 0 },
            X,
            Y,
            W,
            H,
            self.Window,
            Id as isize,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        SendMessageW(Handle, 0x30, self.Font as usize, 1);
        SetWindowTheme(
            Handle,
            Wide(if Class == "COMBOBOX" {
                "DarkMode_CFD"
            } else {
                "DarkMode_Explorer"
            })
            .as_ptr(),
            std::ptr::null(),
        );
        self.Controls.borrow_mut().push(ControlLayout {
            Handle,
            Id,
            X,
            Y,
            W,
            H,
        });
        Handle
    }
    unsafe fn Label(&self, Text: &str, X: i32, Y: i32, W: i32) {
        self.Control("STATIC", Text, 0, X, Y, W, 22, 0);
    }
    unsafe fn Edit(&self, Text: &str, Id: i32, X: i32, Y: i32, W: i32) {
        self.Control("EDIT", Text, Id, X, Y, W, 28, 0x80);
    }
    unsafe fn Button(&self, Text: &str, Id: i32, X: i32, Y: i32, W: i32) {
        self.Control("BUTTON", Text, Id, X, Y, W, 32, 0xb);
    }
    unsafe fn Check(&self, Text: &str, Id: i32, X: i32, Y: i32, W: i32) {
        self.Control("BUTTON", Text, Id, X, Y, W, 24, 3);
    }
    unsafe fn Combo(&self, Items: &[&str], Id: i32, X: i32, Y: i32, W: i32) {
        let C = self.Control("COMBOBOX", "", Id, X, Y, W, 240, 3 | 0x200000 | 0x210);
        SetWindowSubclass(C, Some(appearance::ComboProc), 1, self.Font as usize);
        for Item in Items {
            SendMessageW(C, 0x143, 0, Wide(Item).as_ptr() as isize);
        }
        SendMessageW(C, 0x14e, 0, 0);
    }
    unsafe fn Get(&self, Id: i32) -> String {
        let C = GetDlgItem(self.Window, Id);
        let mut B = vec![0u16; GetWindowTextLengthW(C).max(0) as usize + 1];
        let N = GetWindowTextW(C, B.as_mut_ptr(), B.len() as i32);
        String::from_utf16_lossy(&B[..N.max(0) as usize])
    }
    unsafe fn Set(&self, Id: i32, Text: &str) {
        #[cfg(test)]
        TEXT_WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        SetWindowTextW(GetDlgItem(self.Window, Id), Wide(Text).as_ptr());
    }
    unsafe fn Checked(&self, Id: i32) -> bool {
        SendMessageW(GetDlgItem(self.Window, Id), 0xf0, 0, 0) == 1
    }
    unsafe fn SetCheck(&self, Id: i32, Value: bool) {
        SendMessageW(GetDlgItem(self.Window, Id), 0xf1, Value as usize, 0);
    }
    unsafe fn Selection(&self, Id: i32) -> usize {
        SendMessageW(GetDlgItem(self.Window, Id), 0x147, 0, 0).max(0) as usize
    }
    unsafe fn Select(&self, Id: i32, Value: usize) {
        SendMessageW(GetDlgItem(self.Window, Id), 0x14e, Value, 0);
    }
    unsafe fn Status(&self, Text: &str) {
        self.Set(STATUS, Text);
    }
    unsafe fn Build(&self) {
        self.Label("Click interval", 20, 14, 504);
        for (Text, Id, X) in [
            ("Hours", HOUR, 20),
            ("Minutes", MINUTE, 150),
            ("Seconds", SECOND, 280),
            ("Milliseconds", MILLI, 410),
        ] {
            self.Label(Text, X, 40, 114);
            self.Edit("0", Id, X, 64, 114);
        }
        self.Label("Click behavior", 20, 106, 504);
        self.Label("Mouse button", 20, 132, 245);
        self.Label("Click type", 279, 132, 245);
        self.Combo(
            &[
                "Left / Mouse 1",
                "Right / Mouse 2",
                "Middle / Mouse 3",
                "Mouse 4",
                "Mouse 5",
            ],
            BUTTON,
            20,
            156,
            245,
        );
        self.Combo(&["Single click", "Double click"], KIND, 279, 156, 245);
        self.Label("Activation", 20, 196, 504);
        self.Button("Mouse 3 (middle)", BIND, 20, 224, 300);
        self.Combo(&["Toggle on / off", "Only while held"], MODE, 334, 226, 190);
        self.Label(
            "Click the hotkey to change it. Keyboard + mouse supported.",
            20,
            264,
            504,
        );
        self.Control("STATIC", "", EFFECTIVE, 20, 290, 504, 26, 0);
        self.Control("STATIC", "", ADVANCED_SUMMARY, 20, 326, 504, 44, 0);
        self.Check("Random CPS", RANDOM, 20, 330, 155);
        self.Label("Min", 190, 334, 40);
        self.Edit("8", MINCPS, 228, 326, 100);
        self.Label("Max", 354, 334, 40);
        self.Edit("12", MAXCPS, 398, 326, 100);
        self.Check("Ramp up", RAMP, 20, 370, 155);
        self.Label("Start CPS", 190, 374, 80);
        self.Edit("2", STARTCPS, 270, 366, 74);
        self.Label("Seconds", 368, 374, 70);
        self.Edit("3", RAMPSEC, 442, 366, 70);
        self.Check("Fixed position", FIXED, 20, 412, 155);
        self.Label("X", 190, 414, 18);
        self.Edit("0", POSX, 212, 408, 74);
        self.Label("Y", 300, 414, 18);
        self.Edit("0", POSY, 322, 408, 74);
        self.Button("Pick position", PICK, 410, 406, 114);
        self.Label("Stop condition", 20, 452, 160);
        self.Combo(
            &["Until stopped", "After click cycles", "After duration"],
            STOP_KIND,
            20,
            478,
            230,
        );
        self.Edit("1", TIMES, 264, 478, 68);
        self.Label("cycles", 340, 482, 54);
        self.Edit("60", DURATION, 402, 478, 64);
        self.Label("sec", 474, 482, 50);
        self.Check("Stop after", REPEAT, 20, 478, 1);
        self.Check(
            "Stop when selected application loses focus",
            FOCUS,
            20,
            518,
            504,
        );
        self.Combo(&[], APPLICATION, 20, 548, 376);
        self.Button("Refresh", REFRESH, 410, 546, 114);
        self.Button("Record clicks", RECORD, 20, 592, 160);
        self.Button("Play recording", PLAY, 194, 592, 160);
        self.Control("STATIC", "No recording yet", RECINFO, 370, 596, 154, 28, 0);
        self.Button("Start clicking", START, 20, 640, 245);
        self.Button("Stop / F12", STOP, 279, 640, 245);
        self.Control(
            "STATIC",
            "0 clicks | 0.0 measured CPS",
            STATS,
            20,
            682,
            794,
            22,
            0,
        );
        self.Control("STATIC", "", STATUS, 20, 706, 794, 40, 0);
        self.Control("STATIC", "", 0, 544, 14, 1, 616, 0x11);
        self.Label("Active profile", 564, 14, 250);
        self.Control("LISTBOX", "", LIST, 564, 40, 250, 130, 1 | 0x200000);
        self.Label("Profile name", 564, 190, 250);
        self.Edit("Default", NAME, 564, 214, 250);
        self.Button("Save profile", SAVE, 564, 256, 250);
        self.Button("New", NEW, 564, 298, 118);
        self.Button("Duplicate", COPY, 696, 298, 118);
        self.Button("Delete profile", DELETE, 564, 340, 250);
        self.Button("Settings", SETTINGS, 564, 382, 250);
        self.Label("Profiles include all settings.", 564, 432, 250);
        self.Label("F12 always stops activity.", 564, 460, 250);
        self.Label("Lock and sleep always stop.", 564, 488, 250);
        self.Label("Timing pattern", 564, 530, 250);
        self.Combo(
            &[
                "Independent randomness",
                "Correlated variation",
                "Bell-shaped variation",
                "Drift and jitter",
                "Motor timing",
                "Personal rhythm",
            ],
            TIMING_PATTERN,
            564,
            556,
            250,
        );
        self.Label("Timing smoothness (%)", 564, 594, 250);
        self.Edit("80", TIMING_MEMORY, 564, 618, 250);
        self.Button("Rhythm settings / Tester", TESTER, 564, 650, 250);
        self.Button("Show advanced", VIEW, 20, 752, 794);
    }
    unsafe fn FillApplications(&self) {
        let Control = GetDlgItem(self.Window, APPLICATION);
        SendMessageW(Control, 0x14b, 0, 0);
        for (Label, _) in &self.FocusChoices {
            SendMessageW(Control, 0x143, 0, Wide(Label).as_ptr() as isize);
        }
        self.Select(APPLICATION, 0);
    }
    unsafe fn Ready(&self) {
        self.Status(&format!(
            "Ready. {} {}. F12 stops.",
            BindingName(&self.Keys),
            if self.Selection(MODE) == 1 {
                "clicks while held"
            } else {
                "toggles clicking"
            }
        ));
    }
    unsafe fn UpdateRate(&self) {
        let O = &self.Profiles[self.Selected].Rhythm;
        let ScaledPersonal =
            self.Checked(RANDOM) && self.Selection(TIMING_PATTERN) == 5 && O.PersonalScale;
        let Rate = if ScaledPersonal {
            format!(
                "Personal target {:.2} clicks/s | {}",
                O.PersonalTargetCps,
                if self.Selection(KIND) == 1 {
                    format!("{:.2} pairs/s", O.PersonalTargetCps / 2.0)
                } else if O.PersonalBounds {
                    "Min/Max limits on".into()
                } else {
                    "Min/Max limits off".into()
                }
            )
        } else if self.Checked(RANDOM) {
            let Min = self.Get(MINCPS).parse::<f64>().unwrap_or(0.0);
            let Max = self.Get(MAXCPS).parse::<f64>().unwrap_or(0.0);
            if self.Selection(KIND) == 1 {
                format!(
                    "{Min}-{Max} clicks/s | {:.1}-{:.1} pairs/s",
                    Min / 2.0,
                    Max / 2.0
                )
            } else {
                format!("{Min}-{Max} clicks/s")
            }
        } else {
            let Ms = [
                (HOUR, 3600000.0),
                (MINUTE, 60000.0),
                (SECOND, 1000.0),
                (MILLI, 1.0),
            ]
            .iter()
            .map(|(Id, Scale)| self.Get(*Id).parse::<f64>().unwrap_or(0.0) * Scale)
            .sum::<f64>();
            let Cps = if Ms > 0.0 { 1000.0 / Ms } else { 0.0 };
            if self.Selection(KIND) == 1 {
                format!("{Cps:.1} clicks/s | {:.1} double-click pairs/s", Cps / 2.0)
            } else {
                format!("{Cps:.1} clicks/s")
            }
        };
        self.Set(EFFECTIVE, &Rate);
    }
    unsafe fn ApplyView(&mut self, View: ViewMode) {
        // Presentation only: keep every control, draft value, profile and worker job intact.
        self.View = View;
        self.Set(
            VIEW,
            if View == ViewMode::Simple {
                "Show advanced"
            } else {
                "Hide advanced"
            },
        );
        // Move focus out of a field that is about to be hidden. Do not request foreground.
        let Focus = GetFocus();
        if self
            .Controls
            .borrow()
            .iter()
            .any(|C| C.Handle == Focus && C.RectFor(View).is_none())
        {
            SetFocus(GetDlgItem(self.Window, VIEW));
        }
        for C in self.Controls.borrow().iter() {
            if let Some((X, Y, W, H)) = C.RectFor(View) {
                MoveWindow(C.Handle, X, Y, W, H, 0);
                ShowWindow(C.Handle, 5);
            } else {
                ShowWindow(C.Handle, 0);
            }
        }
        // Retain position/z-order/activation while resizing around the visible controls.
        SetWindowPos(
            self.Window,
            0,
            0,
            0,
            850,
            if View == ViewMode::Simple { 574 } else { 836 },
            0x16,
        );
        InvalidateRect(self.Window, std::ptr::null(), 1);
        self.UpdateAdvancedSummary();
    }
    unsafe fn UpdateAdvancedSummary(&self) {
        let mut Active = Vec::new();
        if self.Checked(RANDOM)
            && self.Selection(TIMING_PATTERN) == 5
            && self.Profiles[self.Selected].Rhythm.PersonalScale
        {
            let O = &self.Profiles[self.Selected].Rhythm;
            Active.push(format!(
                "personal target {:.2} CPS; strength {:.0}%; pauses {}",
                O.PersonalTargetCps,
                O.PersonalStrength,
                if O.PersonalIncludePauses {
                    "included"
                } else {
                    "excluded"
                }
            ));
        } else if self.Checked(RANDOM) {
            Active.push(format!(
                "{} {}–{} CPS",
                match self.Selection(TIMING_PATTERN) {
                    1 => "correlated",
                    2 => "bell-shaped",
                    3 => "drift and jitter",
                    4 => "motor timing",
                    5 => "personal rhythm",
                    _ => "random",
                },
                self.Get(MINCPS),
                self.Get(MAXCPS)
            ));
        }
        if self.Checked(RAMP) {
            Active.push(format!(
                "ramp from {} CPS / {} s",
                self.Get(STARTCPS),
                self.Get(RAMPSEC)
            ));
        }
        if self.Selection(STOP_KIND) == 1 {
            Active.push(format!("stop after {} cycles", self.Get(TIMES)));
        }
        if self.Checked(FIXED) {
            Active.push(format!("fixed ({}, {})", self.Get(POSX), self.Get(POSY)));
        }
        if self.Selection(STOP_KIND) == 2 {
            Active.push(format!("stop after {} seconds", self.Get(DURATION)));
        }
        if self.Checked(FOCUS) {
            Active.push("stop on focus loss".into());
        }
        if !self.Recorded.is_empty() {
            Active.push(format!("{} recorded clicks saved", self.Recorded.len()));
        }
        let Rhythm = &self.Profiles[self.Selected].Rhythm;
        if Rhythm.HoldMaxMs > 0.0 {
            Active.push(format!("hold {}–{} ms", Rhythm.HoldMinMs, Rhythm.HoldMaxMs));
        }
        if Rhythm.SlowdownPercent > 0.0 {
            Active.push(format!(
                "slowdown {}% / {} s",
                Rhythm.SlowdownPercent, Rhythm.SlowdownSeconds
            ));
        }
        self.Set(
            ADVANCED_SUMMARY,
            &if Active.is_empty() {
                "Until stopped · Follow cursor · No speed modifiers".into()
            } else {
                format!("Advanced settings: {}.", Active.join("; "))
            },
        );
    }
    unsafe fn ReadProfile(&self) -> Result<Profile, String> {
        let U = |Id: i32| {
            self.Get(Id).trim().parse::<u64>().map_err(|_| {
                "Enter whole, non-negative numbers for interval and repeat.".to_string()
            })
        };
        let D = |Id: i32| {
            self.Get(Id)
                .trim()
                .parse::<f64>()
                .map_err(|_| "Enter valid numbers for CPS and ramp duration.".to_string())
        };
        let Interval = (|| -> Result<_, String> {
            let V = (U(HOUR)?, U(MINUTE)?, U(SECOND)?, U(MILLI)?);
            let Ms =
                V.0.checked_mul(3600000)
                    .and_then(|N| V.1.checked_mul(60000).and_then(|M| N.checked_add(M)))
                    .and_then(|N| V.2.checked_mul(1000).and_then(|S| N.checked_add(S)))
                    .and_then(|N| N.checked_add(V.3));
            if !Ms.is_some_and(|N| (1..=86400000).contains(&N)) {
                return Err("Set an interval from 1 millisecond to 24 hours.".into());
            }
            Ok(V)
        })();
        let Interval = match Interval {
            Ok(V) => V,
            Err(_) if self.Checked(RANDOM) => {
                let Old = &self.Profiles[self.Selected];
                (Old.Hours, Old.Minutes, Old.Seconds, Old.Millis)
            }
            Err(E) => return Err(E),
        };
        let P = Profile {
            Rhythm: self.Profiles[self.Selected].Rhythm.clone(),
            Name: self.Get(NAME).trim().into(),
            Hours: Interval.0,
            Minutes: Interval.1,
            Seconds: Interval.2,
            Millis: Interval.3,
            Button: self.Selection(BUTTON),
            Double: self.Selection(KIND) == 1,
            DurationSeconds: if self.Selection(STOP_KIND) == 2 {
                let N = U(DURATION)?;
                if N == 0 {
                    return Err("Duration must be at least 1 second.".into());
                }
                N
            } else {
                0
            },
            FocusEnabled: self.Checked(FOCUS),
            FocusExe: self
                .FocusChoices
                .get(self.Selection(APPLICATION))
                .map(|(_, P)| P.clone())
                .unwrap_or_default(),
            FocusLabel: self
                .FocusChoices
                .get(self.Selection(APPLICATION))
                .map(|(L, _)| L.clone())
                .unwrap_or_default(),
            Repeat: if self.Selection(STOP_KIND) == 1 {
                let N = U(TIMES)?;
                if N == 0 {
                    return Err("Repeat count must be at least 1.".into());
                }
                N
            } else {
                0
            },
            Fixed: self.Checked(FIXED),
            X: self
                .Get(POSX)
                .trim()
                .parse()
                .map_err(|_| "X must be a whole number (negative coordinates are allowed).")?,
            Y: self
                .Get(POSY)
                .trim()
                .parse()
                .map_err(|_| "Y must be a whole number (negative coordinates are allowed).")?,
            Keys: self.Keys.clone(),
            Held: self.Selection(MODE) == 1,
            Random: self.Checked(RANDOM),
            TimingPattern: TimingPattern::FromIndex(self.Selection(TIMING_PATTERN)),
            TimingMemory: D(TIMING_MEMORY)? / 100.0,
            MinCps: D(MINCPS)?,
            MaxCps: D(MAXCPS)?,
            Ramp: self.Checked(RAMP),
            StartCps: D(STARTCPS)?,
            RampSeconds: D(RAMPSEC)?,
            Recording: self.Recorded.clone(),
        };
        P.Validate()?;
        Ok(P)
    }
    unsafe fn LoadProfile(&mut self) {
        self.PendingPlayback = false;
        let P = self.Profiles[self.Selected].clone();
        self.FocusChoices = if P.FocusExe.is_empty() {
            vec![]
        } else {
            vec![(P.FocusLabel.clone(), P.FocusExe.clone())]
        };
        self.FillApplications();
        self.SetCheck(FOCUS, P.FocusEnabled);
        self.Set(DURATION, &P.DurationSeconds.max(1).to_string());
        self.Select(
            STOP_KIND,
            if P.DurationSeconds > 0 {
                2
            } else if P.Repeat > 0 {
                1
            } else {
                0
            },
        );
        self.Keys = P.Keys.clone();
        self.Recorded = P.Recording.clone();
        for (Id, Value) in [
            (NAME, P.Name),
            (HOUR, P.Hours.to_string()),
            (MINUTE, P.Minutes.to_string()),
            (SECOND, P.Seconds.to_string()),
            (MILLI, P.Millis.to_string()),
            (TIMES, P.Repeat.max(1).to_string()),
            (POSX, P.X.to_string()),
            (POSY, P.Y.to_string()),
            (MINCPS, P.MinCps.to_string()),
            (MAXCPS, P.MaxCps.to_string()),
            (STARTCPS, P.StartCps.to_string()),
            (RAMPSEC, P.RampSeconds.to_string()),
        ] {
            self.Set(Id, &Value);
        }
        self.Select(BUTTON, P.Button);
        self.Select(KIND, P.Double as usize);
        self.Select(MODE, P.Held as usize);
        self.Select(TIMING_PATTERN, P.TimingPattern as usize);
        self.Set(TIMING_MEMORY, &(P.TimingMemory * 100.0).to_string());
        for (Id, Value) in [
            (REPEAT, P.Repeat > 0),
            (FIXED, P.Fixed),
            (RANDOM, P.Random),
            (RAMP, P.Ramp),
        ] {
            self.SetCheck(Id, Value);
        }
        self.Set(BIND, &BindingName(&self.Keys));
        self.UpdateRecording();
        self.UpdateEnabled();
        self.UpdateAdvancedSummary();
        self.Armed = false;
        self.Ready();
    }
    unsafe fn UpdateEnabled(&self) {
        let Editable = !self.Active && self.Recording.is_none();
        let O = &self.Profiles[self.Selected].Rhythm;
        let ScaledPersonal = self.Selection(TIMING_PATTERN) == 5 && O.PersonalScale;
        self.Set(
            RANDOM,
            if ScaledPersonal {
                "Personal rhythm"
            } else {
                "Random CPS"
            },
        );
        EnableWindow(
            GetDlgItem(self.Window, TIMING_PATTERN),
            (Editable && self.Checked(RANDOM)) as i32,
        );
        EnableWindow(
            GetDlgItem(self.Window, TIMING_MEMORY),
            (Editable && self.Checked(RANDOM) && self.Selection(TIMING_PATTERN) == 1) as i32,
        );
        for Id in [DURATION, FOCUS, APPLICATION, REFRESH, STOP_KIND] {
            EnableWindow(GetDlgItem(self.Window, Id), Editable as i32);
        }
        for Id in HOUR..=RAMPSEC {
            EnableWindow(
                GetDlgItem(self.Window, Id),
                (!self.Active && self.Recording.is_none()) as i32,
            );
        }
        if !self.Active && self.Recording.is_none() {
            for Id in [HOUR, MINUTE, SECOND, MILLI] {
                EnableWindow(GetDlgItem(self.Window, Id), (!self.Checked(RANDOM)) as i32);
            }
            EnableWindow(
                GetDlgItem(self.Window, DURATION),
                (self.Selection(STOP_KIND) == 2) as i32,
            );
            for Id in [APPLICATION, REFRESH] {
                EnableWindow(GetDlgItem(self.Window, Id), self.Checked(FOCUS) as i32);
            }
            for Id in [MINCPS, MAXCPS] {
                EnableWindow(
                    GetDlgItem(self.Window, Id),
                    (self.Checked(RANDOM) && (!ScaledPersonal || O.PersonalBounds)) as i32,
                );
            }
            for Id in [STARTCPS, RAMPSEC] {
                EnableWindow(GetDlgItem(self.Window, Id), self.Checked(RAMP) as i32);
            }
            EnableWindow(
                GetDlgItem(self.Window, TIMES),
                (self.Selection(STOP_KIND) == 1) as i32,
            );
            for Id in [POSX, POSY] {
                EnableWindow(GetDlgItem(self.Window, Id), self.Checked(FIXED) as i32);
            }
        }
        for Id in [LIST, NAME, SAVE, NEW, COPY, DELETE, START, PLAY] {
            EnableWindow(
                GetDlgItem(self.Window, Id),
                (!self.Active && self.Recording.is_none()) as i32,
            );
        }
        EnableWindow(GetDlgItem(self.Window, RECORD), (!self.Active) as i32);
        self.Set(
            START,
            &if self.Selection(MODE) == 1 {
                format!("Hold {}", BindingName(&self.Keys))
            } else {
                "Start clicking".into()
            },
        );
        EnableWindow(
            GetDlgItem(self.Window, START),
            (Editable && self.InputAvailable && self.Selection(MODE) == 0) as i32,
        );
        self.UpdateRate();
    }
    unsafe fn RefreshList(&self) {
        let L = GetDlgItem(self.Window, LIST);
        SendMessageW(L, 0x184, 0, 0);
        for (I, P) in self.Profiles.iter().enumerate() {
            let Text = if I == self.Selected {
                format!("{} (active)", P.Name)
            } else {
                P.Name.clone()
            };
            SendMessageW(L, 0x180, 0, Wide(&Text).as_ptr() as isize);
        }
        SendMessageW(L, 0x186, self.Selected, 0);
    }
    unsafe fn UpdateRecording(&self) {
        self.Set(
            RECINFO,
            &if self.Recorded.is_empty() {
                "No recording yet".into()
            } else {
                format!("{} recorded clicks", self.Recorded.len())
            },
        );
    }
    unsafe fn Store(&mut self) -> bool {
        match self.ReadProfile() {
            Ok(P) => {
                self.Profiles[self.Selected] = P;
                self.RefreshList();
                true
            }
            Err(E) => {
                self.Status(&E);
                false
            }
        }
    }
    unsafe fn Persist(&mut self) {
        match Save(&self.Profiles, self.Selected) {
            Ok(()) => {
                self.LoadFailed = false;
                self.Status("Profile saved.");
            }
            Err(E) => self.Status(&E),
        }
    }
    unsafe fn Stop(&mut self, Message: &str) {
        self.PendingPlayback = false;
        safety::ClearTarget();
        self.Epoch = self.Gate.Cancel();
        self.Active = false;
        self.Playback = false;
        if self.Recording.take().is_some() {
            self.Set(RECORD, "Record clicks");
            self.UpdateRecording();
        }
        self.Binding = None;
        self.Picking = None;
        self.Set(BIND, &BindingName(&self.Keys));
        self.Set(PICK, "Pick position");
        self.UpdateEnabled();
        self.Status(Message);
    }
    unsafe fn Start(&mut self, Playback: bool) {
        if !self.InputAvailable || safety::Blocked() {
            self.Status("Input or Windows session monitoring is unavailable. Clicking is stopped.");
            return;
        }
        if self.Active
            || self.Binding.is_some()
            || self.Picking.is_some()
            || self.Recording.is_some()
        {
            return;
        }
        match self.ReadProfile() {
            Ok(P) => {
                self.Epoch = self.Gate.Cancel();
                if P.FocusEnabled {
                    match safety::MatchForeground(&P.FocusExe) {
                        Ok(Target) => safety::SetTarget(Some(Target)),
                        Err(E) => {
                            self.Status(&E);
                            return;
                        }
                    }
                } else {
                    safety::ClearTarget();
                }
                if Playback && P.Recording.is_empty() {
                    self.Status("Record some mouse clicks before playing back.");
                    return;
                }
                self.Count = 0;
                self.Emitted = 0;
                self.MeasuredCps = 0.0;
                self.Set(STATS, "0 clicks | 0.0 measured CPS");
                self.Active = true;
                self.Playback = Playback;
                if self
                    .Jobs
                    .send(Job {
                        Profile: P,
                        Playback,
                        Epoch: self.Epoch,
                    })
                    .is_err()
                {
                    self.Stop("The click worker stopped. Reopen PulseClick.");
                    return;
                }
                self.UpdateEnabled();
                self.Status(if Playback {
                    "Playing recording. F12 stops."
                } else {
                    "Clicking. Release the hotkey in held mode, or press F12 to stop."
                });
            }
            Err(E) => self.Status(&E),
        }
    }
    unsafe fn Command(&mut self, Id: i32, Notification: usize) {
        match Id {
            TESTER => {
                self.Stop("Clicking tester opened. Clicking is stopped.");
                self.Armed = false;
                if let Err(E) = tester::Open(
                    self.Window,
                    self.Profiles[self.Selected].Rhythm.clone(),
                    self.Get(MINCPS).parse().unwrap_or(8.0),
                    self.Get(MAXCPS).parse().unwrap_or(12.0),
                ) {
                    self.Status(&E);
                }
            }
            SETTINGS => {
                if let Err(E) = setup::Open(self.Window as _, setup::Mode::Preferences) {
                    self.Status(&E);
                }
            }
            Id if Id == tray::OPEN as i32 => tray::Show(self.Window),
            Id if Id == tray::STOP as i32 => self.Stop("Clicking stopped."),
            Id if Id == tray::SETTINGS as i32 => {
                if let Err(E) = setup::Open(self.Window as _, setup::Mode::Preferences) {
                    self.Status(&E);
                }
            }
            Id if Id == tray::EXIT as i32 => self.Exit(),
            VIEW if Notification == 0 => {
                self.ApplyView(if self.View == ViewMode::Simple {
                    ViewMode::Advanced
                } else {
                    ViewMode::Simple
                });
                if let Err(E) =
                    WriteSettings(&DataPath().with_file_name("view.txt"), self.View.Text())
                {
                    self.Status(&format!(
                        "View changed, but the view preference could not be saved: {E}"
                    ));
                }
            }
            START => {
                if self.Selection(MODE) == 1 {
                    self.Status("Held mode is ready. Hold your assigned hotkey to click.");
                } else {
                    self.Start(false);
                }
            }
            STOP => self.Stop("Stopped."),
            REFRESH => {
                let Existing = self.FocusChoices.get(self.Selection(APPLICATION)).cloned();
                self.FocusChoices = safety::Applications();
                if let Some(E) = &Existing {
                    if !self
                        .FocusChoices
                        .iter()
                        .any(|(_, P)| P.eq_ignore_ascii_case(&E.1))
                    {
                        self.FocusChoices.insert(0, E.clone());
                    }
                }
                self.FillApplications();
                if let Some((_, Exe)) = Existing {
                    if let Some(I) = self
                        .FocusChoices
                        .iter()
                        .position(|(_, P)| P.eq_ignore_ascii_case(&Exe))
                    {
                        self.Select(APPLICATION, I);
                    }
                }
            }
            MODE | KIND | STOP_KIND if Notification == 1 => {
                self.UpdateEnabled();
                if !self.Active {
                    self.Ready();
                }
            }
            TIMING_PATTERN if Notification == 1 => self.UpdateEnabled(),
            BIND => {
                self.Stop("Waiting for a key or mouse button. Modifier chords are supported; F12 cancels.");
                self.Binding = Some(Instant::now() + Duration::from_millis(300));
                self.BindingModifiers.clear();
                self.Set(BIND, "Press your key / mouse button…");
            }
            PICK => {
                self.Stop("Move to the target, then left click. F12 cancels.");
                self.Picking = Some(Instant::now() + Duration::from_millis(300));
                self.Set(PICK, "Click target…");
            }
            RECORD => {
                if self.Recording.is_some() {
                    self.Stop("Recording stopped. Save the profile to keep it.");
                } else {
                    self.Stop("Recording starts in 1 second. Mouse clicks outside this window are captured. F12 stops.");
                    self.Recorded.clear();
                    self.LastRecord = Instant::now() + Duration::from_secs(1);
                    self.Recording = Some(self.LastRecord);
                    self.Set(RECORD, "Finish recording");
                    self.UpdateEnabled();
                    self.UpdateRecording();
                }
            }
            PLAY => {
                if self.Checked(FOCUS) {
                    self.PendingPlayback = true;
                    self.Status("Switch to the selected application, then use your hotkey to play the recording.");
                } else {
                    self.Start(true);
                }
            }
            SAVE => {
                if self.Store() {
                    self.Persist();
                }
            }
            NEW | COPY => {
                if !self.Store() {
                    return;
                }
                if self.Profiles.len() >= 200 {
                    self.Status("Up to 200 profiles are supported.");
                    return;
                }
                let mut P = if Id == COPY {
                    self.Profiles[self.Selected].clone()
                } else {
                    Profile::default()
                };
                let Base = if Id == COPY {
                    format!("{} copy", P.Name)
                } else {
                    "New profile".into()
                };
                P.Name = Base.clone();
                let mut N = 2;
                while self.Profiles.iter().any(|Old| Old.Name == P.Name) {
                    P.Name = format!("{Base} {N}");
                    N += 1;
                }
                if P.Name.len() > 120 {
                    P.Name = format!("Profile {}", self.Profiles.len() + 1);
                }
                self.Profiles.push(P);
                self.Selected = self.Profiles.len() - 1;
                self.RefreshList();
                self.LoadProfile();
                self.Persist();
            }
            DELETE => {
                if self.Profiles.len() == 1 {
                    self.Status(
                        "Keep at least one profile. Create another before deleting this one.",
                    );
                    return;
                }
                self.Profiles.remove(self.Selected);
                self.Selected = self.Selected.min(self.Profiles.len() - 1);
                self.RefreshList();
                self.LoadProfile();
                self.Persist();
            }
            LIST if Notification == 1 => {
                let New = SendMessageW(GetDlgItem(self.Window, LIST), 0x188, 0, 0);
                if New >= 0 && (New as usize) < self.Profiles.len() && New as usize != self.Selected
                {
                    if self.Store() {
                        self.Selected = New as usize;
                        self.RefreshList();
                        self.LoadProfile();
                        if !self.LoadFailed {
                            self.Persist();
                        }
                    } else {
                        self.RefreshList();
                    }
                }
            }
            RANDOM | RAMP | REPEAT | FIXED | FOCUS => self.UpdateEnabled(),
            HOUR | MINUTE | SECOND | MILLI | MINCPS | MAXCPS if Notification == 0x300 => {
                self.UpdateRate()
            }
            _ => {}
        }
    }
    unsafe fn Tick(&mut self) {
        if tester::JustClosed() {
            self.IgnoreInputsBefore = Instant::now();
            self.Armed = false;
            if !safety::Blocked() {
                self.Ready();
            }
        }
        if let Some((Options, Personal)) = tester::Take() {
            self.Profiles[self.Selected].Rhythm = Options;
            if Personal {
                self.Select(TIMING_PATTERN, 5);
                self.SetCheck(RANDOM, true);
            } else if self.Selection(TIMING_PATTERN) == 5
                && (self.Profiles[self.Selected].Rhythm.Training.len() < 20
                    || self.Profiles[self.Selected].Rhythm.Validation.len() < 20)
            {
                self.Select(TIMING_PATTERN, 0);
            }
            self.UpdateEnabled();
            self.Armed = false;
            if !self.LoadFailed && self.Store() {
                self.Persist();
            }
        }
        INPUT_PENDING.store(false, std::sync::atomic::Ordering::Release);
        let Revision = safety::Revision();
        if Revision != self.SafetyRevision {
            self.SafetyRevision = Revision;
            self.IgnoreInputsBefore = Instant::now();
            self.Stop(safety::Message());
            self.Armed = false;
        }
        if let Some(Icon) = self.Tray.as_mut() {
            Icon.Status(if self.Recording.is_some() {
                "Recording"
            } else if self.Playback && self.Active {
                "Playing recording"
            } else if self.Active {
                "Clicking"
            } else {
                "Ready"
            });
        }
        if Instant::now() >= self.NextUpdateCheck {
            self.NextUpdateCheck = Instant::now() + Duration::from_secs(6 * 60 * 60);
            if self.Preferences.Updates
                && !self.UpdateStaged
                && self.Updates.as_ref().is_none_or(|C| {
                    matches!(
                        C.Snapshot(),
                        updates::Status::Idle
                            | updates::Status::Current
                            | updates::Status::Unavailable(_)
                    )
                })
            {
                self.StartUpdates();
            }
        }
        while let Ok(E) = self.Input.try_recv() {
            if tester::IsOpen() {
                if E.Key == 123 && E.Down {
                    tester::Stop();
                }
                continue;
            }
            if E.At < self.IgnoreInputsBefore {
                continue;
            }
            if E.Key == 123 && E.Down {
                self.Stop("Stopped with F12.");
                self.Armed = false;
                continue;
            }
            if let Some(At) = self.Binding {
                if E.At < At {
                    continue;
                }
                if E.Down && IsModifier(E.Key) {
                    self.BindingModifiers = E
                        .Pressed
                        .iter()
                        .copied()
                        .filter(|K| IsModifier(*K))
                        .collect();
                }
                let Keys = if E.Down && !IsModifier(E.Key) {
                    Some(
                        E.Pressed
                            .iter()
                            .copied()
                            .filter(|K| IsModifier(*K) || *K == E.Key)
                            .collect::<Vec<_>>(),
                    )
                } else if !E.Down && IsModifier(E.Key) && !self.BindingModifiers.is_empty() {
                    Some(self.BindingModifiers.clone())
                } else {
                    None
                };
                if let Some(Keys) = Keys {
                    self.Keys = Keys;
                    self.Binding = None;
                    self.Armed = false;
                    self.Set(BIND, &BindingName(&self.Keys));
                    self.UpdateEnabled();
                    self.Status("Hotkey set. Save the profile to keep it.");
                }
                continue;
            }
            if let Some(At) = self.Picking {
                if E.At >= At && E.Key == 1 && E.Down {
                    self.Set(POSX, &E.Position.X.to_string());
                    self.Set(POSY, &E.Position.Y.to_string());
                    self.SetCheck(FIXED, true);
                    self.Picking = None;
                    self.Set(PICK, "Pick position");
                    self.UpdateEnabled();
                    self.Status("Position selected.");
                }
                continue;
            }
            if let Some(At) = self.Recording {
                if E.At >= At
                    && E.Down
                    && matches!(E.Key, 1 | 2 | 4 | 5 | 6)
                    && GetAncestor(WindowFromPoint(E.Position), 2) != self.Window
                {
                    if self.Recorded.len() >= 100_000 {
                        self.Stop("Recording reached 100,000 clicks and stopped.");
                        continue;
                    }
                    self.Recorded.push(RecordedClick {
                        DelayMs: E
                            .At
                            .saturating_duration_since(self.LastRecord)
                            .as_millis()
                            .min(86_400_000) as u64,
                        X: E.Position.X,
                        Y: E.Position.Y,
                        Button: match E.Key {
                            1 => 0,
                            2 => 1,
                            4 => 2,
                            5 => 3,
                            _ => 4,
                        },
                    });
                    self.LastRecord = E.At;
                    self.UpdateRecording();
                }
                continue;
            }
            match ActivationFor(
                &self.Keys,
                &E,
                self.Selection(MODE) == 1,
                self.Active,
                self.Playback,
                &mut self.Armed,
            ) {
                Activation::Start => {
                    let Playback = self.PendingPlayback;
                    self.PendingPlayback = false;
                    self.Start(Playback);
                }
                Activation::Stop => self.Stop(if self.Selection(MODE) == 1 {
                    "Hotkey released. Clicking stopped."
                } else {
                    "Stopped with hotkey."
                }),
                Activation::None => {}
            }
        }
        // Re-arm only after the entire binding is released; never start on a stale down event.
        if !self.Armed {
            if let Some(P) = PRESSED.get() {
                if let Ok(Set) = P.lock() {
                    if self.Keys.iter().all(|K| !Set.contains(K)) {
                        self.Armed = true;
                    }
                }
            }
        }
        let mut UpdatedCount = false;
        while let Ok(E) = self.Engine.try_recv() {
            match E {
                EngineEvent::Count(Epoch, N) if Epoch == self.Epoch => {
                    self.Count = N;
                    UpdatedCount = true;
                }
                EngineEvent::Rate(Epoch, Clicks, Cps) if Epoch == self.Epoch => {
                    self.Emitted = Clicks;
                    self.MeasuredCps = Cps;
                    UpdatedCount = true;
                }
                EngineEvent::Finished(Epoch) if Epoch == self.Epoch => {
                    self.Active = false;
                    safety::ClearTarget();
                    self.UpdateEnabled();
                    self.Status(&format!("Completed {} cycles.", self.Count));
                }
                EngineEvent::DurationReached(Epoch) if Epoch == self.Epoch => {
                    self.Stop("Duration limit reached. Clicking stopped.")
                }
                EngineEvent::Failed(Epoch, E) if Epoch == self.Epoch => self.Stop(&E),
                _ => {}
            }
        }
        if UpdatedCount && IsWindowVisible(self.Window) != 0 {
            self.Set(
                STATS,
                &format!(
                    "{} clicks | {:.1} measured CPS | {} cycles",
                    self.Emitted, self.MeasuredCps, self.Count
                ),
            );
        }
    }
    unsafe fn StartUpdates(&mut self) {
        if !self.Preferences.Updates {
            self.Updates = None;
            self.UpdateStaged = false;
            return;
        }
        if lifecycle::HasStagedUpdate() {
            self.UpdateStaged = true;
            self.Status(if lifecycle::CurrentScope() == lifecycle::Scope::Machine {
                "An update is ready. Open Settings and select Install update."
            } else {
                "An update is ready. It will install when you exit PulseClick."
            });
            return;
        }
        let Installed =
            std::env::current_exe().is_ok_and(|P| lifecycle::ScopeForPath(&P).is_some());
        if !Installed {
            lifecycle::Log(
                "[PulseClick:Updates] Automatic updates are available for installed copies.",
            );
            return;
        }
        let Client = updates::Client::New(self.Window as _);
        Client.Start(true);
        self.Updates = Some(Client);
    }
    unsafe fn UpdateReady(&mut self) {
        let Some(Client) = self.Updates.as_ref() else {
            return;
        };
        match Client.Snapshot() {
            updates::Status::Available(_) => {
                if self.Preferences.Updates {
                    if let Err(E) = Client.Download(self.Preferences.Background) {
                        lifecycle::Log(&format!("[PulseClick:Updates] {E}"));
                    }
                }
            }
            updates::Status::Staged => {
                self.UpdateStaged = true;
                if !self.Active && self.Recording.is_none() {
                    self.Status(if lifecycle::CurrentScope() == lifecycle::Scope::Machine {
                        "An update is ready. Open Settings and select Install update."
                    } else {
                        "An update is ready. It will install when you exit PulseClick."
                    });
                }
            }
            updates::Status::Unavailable(E) | updates::Status::Failed(_, E) => {
                lifecycle::Log(&format!("[PulseClick:Updates] {E}"))
            }
            _ => {}
        }
    }
    unsafe fn Exit(&mut self) {
        self.Stop("PulseClick stopped.");
        if !self.LoadFailed && self.Store() {
            if let Err(E) = Save(&self.Profiles, self.Selected) {
                lifecycle::Log(&format!("[PulseClick:Profiles] {E}"));
            }
        }
        DestroyWindow(self.Window);
    }
}

static mut APP: *mut App = std::ptr::null_mut();
unsafe extern "system" fn WindowProc(Window: HWND, Message: u32, W: usize, L: isize) -> isize {
    match Message {
        INPUT_READY => {
            if !APP.is_null() {
                (*APP).Tick();
            }
            0
        }
        0x18 if W != 0 => {
            if !APP.is_null() {
                (*APP).Set(
                    STATS,
                    &format!(
                        "{} clicks | {:.1} measured CPS | {} cycles",
                        (*APP).Emitted,
                        (*APP).MeasuredCps,
                        (*APP).Count
                    ),
                );
            }
            DefWindowProcW(Window, Message, W, L)
        }
        M if M == lifecycle::PREFERENCES_CHANGED => {
            if !APP.is_null() {
                (*APP).Preferences = lifecycle::Preferences::Load();
                (*APP).StartUpdates();
            }
            0
        }
        M if M == lifecycle::EXIT_APP => {
            if !APP.is_null() {
                (*APP).UpdateStaged = false;
                (*APP).Exit();
            }
            0
        }
        M if M == updates::READY => {
            if !APP.is_null() {
                (*APP).UpdateReady();
            }
            0
        }
        M if M == tray::SHOW => {
            tray::Show(Window);
            0
        }
        M if M == tray::CALLBACK => {
            match L as u32 & 0xffff {
                0x400 | 0x401 | 0x202 | 0x203 => tray::Show(Window),
                0x7b | 0x205 => tray::Menu(Window),
                _ => {}
            }
            0
        }
        M if M == tray::TaskbarMessage() && M != 0 => {
            if !APP.is_null() {
                if let Some(Icon) = (*APP).Tray.as_mut() {
                    if let Err(E) = Icon.Readd() {
                        (*APP).Status(&E);
                        ShowWindow(Window, 4);
                    }
                }
            }
            0
        }
        0x2c => {
            let Item = &mut *(L as *mut MEASUREITEMSTRUCT);
            if Item.Kind == 3 {
                Item.Height = 24;
                return 1;
            }
            DefWindowProcW(Window, Message, W, L)
        }
        0x2b => {
            let Item = &*(L as *const DRAWITEMSTRUCT);
            if Item.Kind == 3 && !APP.is_null() {
                appearance::DrawCombo(Item, (*APP).Font);
                return 1;
            }
            if Item.Kind == 4 && !APP.is_null() {
                appearance::DrawButton(
                    Item.Window,
                    Item.Dc,
                    Item.Rect,
                    Item.State,
                    (*APP).Font,
                    false,
                );
                return 1;
            }
            DefWindowProcW(Window, Message, W, L)
        }
        0x4e => {
            let Header = &*(L as *const NMHDR);
            if Header.Code == (-12i32) as u32 && !APP.is_null() {
                let Draw = &*(L as *const NMCUSTOMDRAW);
                if Draw.Stage == 1 && GetWindowLongW(Header.Window, -16) & 0xf == 3 {
                    appearance::DrawButton(
                        Header.Window,
                        Draw.Dc,
                        Draw.Rect,
                        Draw.State,
                        (*APP).Font,
                        true,
                    );
                    return 4;
                }
            }
            DefWindowProcW(Window, Message, W, L)
        }
        0x111 => {
            if !APP.is_null() {
                (*APP).Command((W & 0xffff) as i32, W >> 16);
            }
            0
        }
        0x113 => {
            if !APP.is_null() {
                (*APP).Tick();
            }
            0
        }
        0x133 | 0x134 | 0x135 | 0x136 | 0x138 => {
            let mut Class = [0u16; 32];
            let N = GetClassNameW(L, Class.as_mut_ptr(), 32);
            let Input = matches!(Message, 0x133 | 0x134)
                || String::from_utf16_lossy(&Class[..N.max(0) as usize]) == "Edit";
            SetBkMode(W as isize, 1);
            SetTextColor(
                W as isize,
                if IsWindowEnabled(L) == 0 {
                    appearance::MUTED
                } else {
                    appearance::TEXT
                },
            );
            SetBkColor(
                W as isize,
                if Input {
                    appearance::SURFACE
                } else {
                    appearance::BACKGROUND
                },
            );
            if !APP.is_null() {
                if Input {
                    (*APP).InputBrush
                } else {
                    (*APP).Brush
                }
            } else {
                GetSysColorBrush(15)
            }
        }
        0x14 => {
            let mut R = RECT::default();
            GetClientRect(Window, &mut R);
            FillRect(
                W as isize,
                &R,
                if APP.is_null() {
                    GetSysColorBrush(15)
                } else {
                    (*APP).Brush
                },
            );
            1
        }
        0x10 => {
            if !APP.is_null() {
                if (*APP).Preferences.Background && (*APP).Tray.is_some() {
                    ShowWindow(Window, 0);
                    return 0;
                }
                (*APP).Exit();
                return 0;
            }
            DestroyWindow(Window);
            0
        }
        0x2 => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(Window, Message, W, L),
    }
}
fn main() {
    // Never use modal error dialogs, foreground requests, or a console window.
    unsafe {
        SetErrorMode(0x8003);
    }
    std::panic::set_hook(Box::new(|Info| {
        let Path = DataPath().with_file_name("error.log");
        if let Some(Parent) = Path.parent() {
            let _ = fs::create_dir_all(Parent);
        }
        let _ = fs::write(Path, format!("[PulseClick:Runtime] {Info}\n"));
    }));
    unsafe {
        match setup::Route() {
            Ok(true) => return,
            Ok(false) => {}
            Err(E) => {
                lifecycle::Log(&format!("[PulseClick:Setup] {E}"));
                return;
            }
        }
        MainWindow();
    }
}
unsafe fn MainWindow() {
    let InstanceLock = CreateMutexW(
        std::ptr::null(),
        0,
        Wide("Local\\PulseClick.Desktop.v1").as_ptr(),
    );
    if InstanceLock == 0 || GetLastError() == 183 {
        if InstanceLock != 0 {
            CloseHandle(InstanceLock);
        }
        if !std::env::args()
            .any(|A| A == "--autostart" || A == "--background" || A == "--background-preview")
        {
            tray::ShowExisting();
        }
        return;
    }
    SetProcessDPIAware();
    let (InputTx, InputRx) = mpsc::channel();
    let _ = EVENTS.set(InputTx);
    let _ = PRESSED.set(Mutex::new(BTreeSet::new()));
    let (JobTx, JobRx) = mpsc::channel::<Job>();
    let (EngineTx, EngineRx) = mpsc::channel();
    let Gate = Arc::new(Gate::New(0));
    let _ = EMERGENCY.set(Gate.clone());
    safety::Initialize(Gate.clone());
    let WorkerGate = Gate.clone();
    let Worker = thread::spawn(move || {
        while let Ok(Job) = JobRx.recv() {
            let Result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                RunJobCore(
                    &Job,
                    &WorkerGate,
                    &EngineTx,
                    |B, P, H| unsafe { SendHeldClick(B, P, H, &WorkerGate, Job.Epoch) },
                    safety::CanClick,
                )
            }));
            if Result.is_err() {
                lifecycle::Log(
                    "[PulseClick:Engine] The click worker encountered an unexpected error.",
                );
                let _ = EngineTx.send(EngineEvent::Failed(
                    Job.Epoch,
                    "Clicking stopped after an unexpected worker error. Start again when ready."
                        .into(),
                ));
                NotifyInput();
            }
        }
    });
    let Instance = GetModuleHandleW(std::ptr::null());
    let Class = Wide("PulseClickWindow");
    let Brush = CreateSolidBrush(appearance::BACKGROUND);
    let InputBrush = CreateSolidBrush(appearance::SURFACE);
    let Wc = WNDCLASSW {
        Style: 3,
        Proc: Some(WindowProc),
        ClsExtra: 0,
        WndExtra: 0,
        Instance,
        Icon: LoadIconW(Instance, 1usize as *const u16),
        Cursor: LoadCursorW(0, 32512usize as *const u16),
        Background: Brush,
        Menu: std::ptr::null(),
        ClassName: Class.as_ptr(),
    };
    if RegisterClassW(&Wc) == 0 {
        return;
    }
    let MutedShow = std::env::args().any(|A| A == "--background-preview");
    let Window = CreateWindowExW(
        0,
        Class.as_ptr(),
        Wide("PulseClick - Auto Clicker").as_ptr(),
        0x00ca0000,
        0x80000000u32 as i32,
        0x80000000u32 as i32,
        850,
        594,
        0,
        0,
        Instance,
        std::ptr::null(),
    );
    if Window == 0 {
        return;
    }
    let Dark = 1i32;
    DwmSetWindowAttribute(Window, 20, &Dark, 4);
    let Caption = appearance::BACKGROUND as i32;
    DwmSetWindowAttribute(Window, 35, &Caption, 4);
    let Font = CreateFontW(
        -17,
        0,
        0,
        0,
        400,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        Wide("Segoe UI").as_ptr(),
    );
    let Heading = CreateFontW(
        -26,
        0,
        0,
        0,
        650,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        Wide("Segoe UI").as_ptr(),
    );
    let Loaded = match fs::read_to_string(DataPath()) {
        Ok(T) => Decode(&T),
        Err(E) if E.kind() == std::io::ErrorKind::NotFound => Ok((vec![Profile::default()], 0)),
        Err(E) => Err(format!("Could not read profiles: {E}")),
    };
    let LoadError = Loaded.as_ref().err().cloned();
    let (Profiles, Selected) = Loaded.unwrap_or((vec![Profile::default()], 0));
    let Small = CreateFontW(
        -15,
        0,
        0,
        0,
        400,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        Wide("Segoe UI").as_ptr(),
    );
    let mut State = Box::new(App {
        PendingPlayback: false,
        SafetyRevision: safety::Revision(),
        IgnoreInputsBefore: Instant::now(),
        InputAvailable: false,
        FocusChoices: vec![],
        Preferences: lifecycle::Preferences::Load(),
        Tray: None,
        Updates: None,
        UpdateStaged: false,
        NextUpdateCheck: Instant::now() + Duration::from_secs(6 * 60 * 60),
        View: ViewMode::Parse(
            &fs::read_to_string(DataPath().with_file_name("view.txt")).unwrap_or_default(),
        ),
        Controls: RefCell::new(Vec::new()),
        Window,
        Font,
        Heading,
        Small,
        Brush,
        InputBrush,
        Profiles,
        Selected,
        Keys: vec![4],
        Input: InputRx,
        Engine: EngineRx,
        Jobs: JobTx,
        Gate,
        Worker: Some(Worker),
        Active: false,
        Playback: false,
        Epoch: 0,
        Count: 0,
        Emitted: 0,
        MeasuredCps: 0.0,
        Binding: None,
        BindingModifiers: vec![],
        Picking: None,
        Recording: None,
        LastRecord: Instant::now(),
        Recorded: vec![],
        Armed: false,
        LoadFailed: LoadError.is_some(),
    });
    State.Build();
    State.RefreshList();
    State.LoadProfile();
    State.ApplyView(State.View);
    APP = &mut *State;
    WAKE_WINDOW.store(Window, std::sync::atomic::Ordering::Release);
    if !MutedShow {
        match tray::Tray::New(Window) {
            Ok(Icon) => State.Tray = Some(Icon),
            Err(E) => State.Status(&E),
        }
    }
    let HookResult = if MutedShow {
        Ok(None)
    } else {
        hooks::HookWorker::Start().map(Some)
    };
    State.InputAvailable = !MutedShow && HookResult.is_ok();
    State.UpdateEnabled();
    if MutedShow {
        State.Status("Layout preview. Global hotkeys are disabled.");
    } else if let Err(E) = &HookResult {
        State.Status(E);
    } else if let Some(E) = LoadError {
        State.Status(&E);
    }
    if SetTimer(Window, 1, 250, std::ptr::null()) == 0 {
        State.Status("The input timer could not start. Close and reopen PulseClick.");
        EnableWindow(GetDlgItem(Window, START), 0);
    }
    let QuietStart = std::env::args().any(|A| A == "--autostart" || A == "--background");
    ShowWindow(
        Window,
        if QuietStart {
            if State.Tray.is_some() {
                0
            } else {
                4
            }
        } else if MutedShow {
            4
        } else {
            5
        },
    );
    if !MutedShow {
        State.StartUpdates();
    }
    let mut Message = MSG::default();
    while GetMessageW(&mut Message, 0, 0, 0) > 0 {
        if !tester::DialogMessage(&mut Message) && IsDialogMessageW(Window, &Message) == 0 {
            TranslateMessage(&Message);
            DispatchMessageW(&Message);
        }
    }
    KillTimer(Window, 1);
    WAKE_WINDOW.store(0, std::sync::atomic::Ordering::Release);
    State.Gate.Cancel();
    APP = std::ptr::null_mut();
    drop(State.Jobs);
    if let Some(Worker) = State.Worker.take() {
        let _ = Worker.join();
    }
    drop(HookResult);
    drop(State.Tray.take());
    drop(State.Updates.take());
    if State.UpdateStaged {
        if let Err(E) = lifecycle::StartMaintenance() {
            lifecycle::Log(&format!("[PulseClick:Updates] {E}"));
        }
    }
    DeleteObject(Font);
    DeleteObject(Heading);
    DeleteObject(Small);
    DeleteObject(Brush);
    DeleteObject(InputBrush);
    CloseHandle(InstanceLock);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn PersonalVersionFourKeepsRawTempoAndVersionFiveRequiresItsSettings() {
        let mut P = Profile {
            Random: true,
            TimingPattern: TimingPattern::Personal,
            ..Profile::default()
        };
        P.Rhythm.Training = vec![
            rhythm::Sample {
                IntervalMs: 100.0,
                HoldMs: 25.0
            };
            25
        ];
        P.Rhythm.Validation = P.Rhythm.Training.clone();
        let New = Encode(&[P.clone()], 0);
        assert!(New.starts_with("PulseClick 5"));
        let Legacy = New
            .lines()
            .map(|Line| {
                if Line == "PulseClick 5" {
                    return "PulseClick 4".to_string();
                }
                if let Some(HexData) = Line.strip_prefix("rhythm ") {
                    let mut J: serde_json::Value =
                        serde_json::from_str(&Unhex(HexData).unwrap()).unwrap();
                    for K in [
                        "PersonalScale",
                        "PersonalTargetCps",
                        "PersonalStrength",
                        "PersonalIncludePauses",
                        "PersonalBounds",
                    ] {
                        J.as_object_mut().unwrap().remove(K);
                    }
                    return format!("rhythm {}", Hex(&J.to_string()));
                }
                Line.into()
            })
            .collect::<Vec<_>>()
            .join("\n");
        let Loaded = Decode(&Legacy).unwrap().0.remove(0);
        assert_eq!(Loaded.Rhythm.Training, P.Rhythm.Training);
        assert!(!Loaded.Rhythm.PersonalScale);
        let Missing = New
            .lines()
            .filter(|L| !L.starts_with("rhythm "))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(Decode(&Missing).is_err());
        assert!(
            Decode(&(New.clone() + New.lines().find(|L| L.starts_with("rhythm ")).unwrap()))
                .is_err()
        );
    }
    #[test]
    fn PersonalTargetReachesEngineWithoutAccumulatingHoldTime() {
        let mut P = Profile {
            Random: true,
            TimingPattern: TimingPattern::Personal,
            Double: true,
            Repeat: 30,
            Ramp: true,
            StartCps: 20.0,
            ..Profile::default()
        };
        P.Rhythm.PersonalStrength = 0.0;
        P.Rhythm.Training = vec![
            rhythm::Sample {
                IntervalMs: 100.0,
                HoldMs: 60.0
            };
            25
        ];
        P.Rhythm.Validation = P.Rhythm.Training.clone();
        // The old Min/Max remain 8-12 but are disabled for this target.
        P.Validate().unwrap();
        let Gate = Gate::New(1);
        let (Tx, _) = mpsc::channel();
        let mut Times = vec![];
        RunJobCore(
            &Job {
                Profile: P,
                Playback: false,
                Epoch: 1,
            },
            &Gate,
            &Tx,
            |_, _, Hold| {
                Times.push(Instant::now());
                thread::sleep(Hold + Duration::from_millis(2));
                Ok(())
            },
            || true,
        );
        assert_eq!(Times.len(), 60);
        let Cps = 59.0 / Times[59].duration_since(Times[0]).as_secs_f64();
        eprintln!(
            "[PulseClick:PersonalTempo] Mock sink with paired holds: {Cps:.3} individual CPS"
        );
        assert!((19.0..21.0).contains(&Cps));
    }
    #[test]
    fn ProfileRoundTrip() {
        let mut P = Profile::default();
        P.Name = "Mouse 3 • game profile".into();
        P.Keys = vec![4, 162];
        P.Held = true;
        P.Random = true;
        P.TimingPattern = TimingPattern::Correlated;
        P.TimingMemory = 0.65;
        P.Rhythm.HoldMinMs = 12.0;
        P.Rhythm.HoldMaxMs = 24.0;
        P.Rhythm.Training = vec![
            rhythm::Sample {
                IntervalMs: 100.0,
                HoldMs: 20.0
            };
            25
        ];
        P.Rhythm.Validation = vec![
            rhythm::Sample {
                IntervalMs: 105.0,
                HoldMs: 22.0
            };
            25
        ];
        P.Ramp = true;
        P.DurationSeconds = 60;
        P.FocusEnabled = true;
        P.FocusExe = "C:\\Games\\Minecraft\\javaw.exe".into();
        P.FocusLabel = "Minecraft 1.8.9".into();
        P.Recording.push(RecordedClick {
            DelayMs: 234,
            X: -1920,
            Y: 300,
            Button: 2,
        });
        assert_eq!(Decode(&Encode(&[P.clone()], 0)).unwrap(), (vec![P], 0));
    }
    #[test]
    fn PersonalProfilesRoundTripAndVersionThreeKeepsItsTiming() {
        let mut P = Profile {
            Random: true,
            TimingPattern: TimingPattern::Personal,
            ..Profile::default()
        };
        P.Rhythm.Training = vec![
            rhythm::Sample {
                IntervalMs: 95.0,
                HoldMs: 18.0
            };
            25
        ];
        P.Rhythm.Validation = vec![
            rhythm::Sample {
                IntervalMs: 105.0,
                HoldMs: 22.0
            };
            25
        ];
        assert_eq!(Decode(&Encode(&[P.clone()], 0)).unwrap().0[0], P);
        P.TimingPattern = TimingPattern::Correlated;
        P.TimingMemory = 0.7;
        let Legacy = Encode(&[P.clone()], 0)
            .lines()
            .filter(|L| !L.starts_with("rhythm "))
            .map(|L| {
                if L == "PulseClick 5" {
                    "PulseClick 3"
                } else {
                    L
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        P.Rhythm = rhythm::Options::default();
        assert_eq!(Decode(&Legacy).unwrap().0[0], P);
    }
    #[test]
    fn RejectCorruptProfile() {
        assert!(Decode("PulseClick 2\n").is_err());
        assert!(Decode("PulseClick 1\nselected 900\n").is_err());
        let mut P = Profile::default();
        P.MaxCps = f64::NAN;
        assert!(Decode(&Encode(&[P], 0)).is_err());
    }
    #[test]
    fn ExistingProfilesMigrateWithoutChangingTheirSettings() {
        let Original = Profile::default();
        let Encoded = Encode(&[Original.clone()], 0);
        let Legacy = Encoded
            .lines()
            .filter(|L| !L.starts_with("rhythm "))
            .map(|L| {
                if L == "PulseClick 5" {
                    "PulseClick 1".into()
                } else if L.starts_with("profile ") {
                    L.split_whitespace().take(20).collect::<Vec<_>>().join(" ")
                } else {
                    L.into()
                }
            })
            .collect::<Vec<String>>()
            .join("\n");
        assert_eq!(Decode(&Legacy).unwrap(), (vec![Original], 0));
    }
    #[test]
    fn DurationInterruptsLongClickAndPlaybackWaits() {
        for Playback in [false, true] {
            let P = Profile {
                Hours: 1,
                DurationSeconds: 1,
                Recording: vec![RecordedClick {
                    DelayMs: 60000,
                    X: 0,
                    Y: 0,
                    Button: 0,
                }],
                ..Profile::default()
            };
            let Gate = Gate::New(0);
            let (Tx, Rx) = mpsc::channel();
            let Started = Instant::now();
            RunJob(
                &Job {
                    Profile: P,
                    Playback,
                    Epoch: 0,
                },
                &Gate,
                &Tx,
                |_, _| panic!("A duration-capped wait must not click"),
            );
            assert!(Started.elapsed() >= Duration::from_millis(950));
            assert!(Started.elapsed() < Duration::from_secs(3));
            assert!(Rx
                .try_iter()
                .any(|E| matches!(E, EngineEvent::DurationReached(0))));
        }
    }
    #[test]
    fn FocusPolicyIsCheckedAfterWaitingAndBeforeInput() {
        for Playback in [false, true] {
            let P = Profile {
                Millis: 5,
                Repeat: 10,
                Recording: vec![RecordedClick {
                    DelayMs: 5,
                    X: 0,
                    Y: 0,
                    Button: 0,
                }],
                ..Profile::default()
            };
            let Gate = Gate::New(0);
            let (Tx, _) = mpsc::channel();
            let Clicks = std::cell::Cell::new(0);
            RunJobControlled(
                &Job {
                    Profile: P,
                    Playback,
                    Epoch: 0,
                },
                &Gate,
                &Tx,
                |_, _| {
                    Clicks.set(Clicks.get() + 1);
                    Ok(())
                },
                || Clicks.get() < 1,
            );
            assert_eq!(Clicks.get(), 1);
            RunJobControlled(
                &Job {
                    Profile: Profile::default(),
                    Playback: false,
                    Epoch: 0,
                },
                &Gate,
                &Tx,
                |_, _| panic!("Lost focus must prevent input"),
                || false,
            );
        }
    }
    #[test]
    fn ViewPreferenceRoundTrip() {
        for View in [ViewMode::Simple, ViewMode::Advanced] {
            assert_eq!(ViewMode::Parse(View.Text()), View);
        }
        assert_eq!(ViewMode::Parse(""), ViewMode::Simple);
        assert_eq!(ViewMode::Parse("invalid"), ViewMode::Simple);
        let Path =
            std::env::temp_dir().join(format!("PulseClick-ViewTest-{}.txt", std::process::id()));
        WriteSettings(&Path, ViewMode::Advanced.Text()).unwrap();
        assert_eq!(
            ViewMode::Parse(&fs::read_to_string(&Path).unwrap()),
            ViewMode::Advanced
        );
        WriteSettings(&Path, ViewMode::Simple.Text()).unwrap();
        assert_eq!(
            ViewMode::Parse(&fs::read_to_string(&Path).unwrap()),
            ViewMode::Simple
        );
        fs::remove_file(Path).unwrap();
    }
    #[test]
    fn IntervalAndValidation() {
        let mut P = Profile::default();
        P.Hours = 1;
        P.Minutes = 2;
        P.Seconds = 3;
        P.Millis = 4;
        assert_eq!(P.IntervalMs(), Some(3_723_004));
        P.Hours = u64::MAX;
        assert!(P.Validate().is_err());
        P = Profile::default();
        P.MinCps = 13.0;
        assert!(P.Validate().is_err());
        P = Profile::default();
        P.Keys = vec![123];
        assert!(P.Validate().is_err());
        for Memory in [f64::NAN, f64::INFINITY, -0.01, 0.951] {
            let P = Profile {
                TimingMemory: Memory,
                ..Profile::default()
            };
            assert!(P.Validate().is_err());
        }
    }
    #[test]
    fn VersionTwoProfilesKeepTheirFocusAndDurationSettings() {
        let Original = Profile {
            DurationSeconds: 15,
            FocusEnabled: true,
            FocusExe: "C:\\Apps\\Test.exe".into(),
            FocusLabel: "Test app".into(),
            Random: true,
            ..Profile::default()
        };
        let Encoded = Encode(&[Original.clone()], 0);
        let Legacy = Encoded
            .lines()
            .filter(|L| !L.starts_with("rhythm "))
            .map(|L| {
                if L == "PulseClick 5" {
                    "PulseClick 2".into()
                } else if L.starts_with("profile ") {
                    L.split_whitespace().take(24).collect::<Vec<_>>().join(" ")
                } else {
                    L.into()
                }
            })
            .collect::<Vec<String>>()
            .join("\n");
        assert_eq!(Decode(&Legacy).unwrap(), (vec![Original], 0));
    }
    #[test]
    fn CorrelatedClickIntervalsRespectRateBoundsAndRamp() {
        let mut P = Profile {
            Random: true,
            MinCps: 20.0,
            MaxCps: 23.0,
            TimingPattern: TimingPattern::Correlated,
            ..Profile::default()
        };
        let mut State = PatternSampler::default();
        let mut Seed = 47;
        for _ in 0..10000 {
            let Delay = P.Delay(10.0, State.Next(P.TimingPattern, P.TimingMemory, &mut Seed));
            let Cps = 1.0 / Delay.as_secs_f64();
            assert!((19.99999..=23.00001).contains(&Cps));
        }
        P.Ramp = true;
        P.StartCps = 15.0;
        P.RampSeconds = 1.0;
        assert!((1.0 / P.Delay(0.0, 0.9).as_secs_f64() - 15.0).abs() < 0.0001);
        P.Random = false;
        P.Ramp = false;
        assert_eq!(P.Delay(10.0, 0.1), P.Delay(10.0, 0.9));
    }
    #[test]
    fn RandomAndRampRates() {
        let mut P = Profile::default();
        P.Random = true;
        assert_eq!(P.Delay(100.0, 0.0), Duration::from_secs_f64(1.0 / 8.0));
        assert_eq!(P.Delay(100.0, 1.0), Duration::from_secs_f64(1.0 / 12.0));
        P.Ramp = true;
        P.StartCps = 2.0;
        P.RampSeconds = 4.0;
        assert_eq!(P.Delay(0.0, 0.0), Duration::from_millis(500));
        assert_eq!(P.Delay(2.0, 0.0), Duration::from_millis(200));
        assert_eq!(P.Delay(4.0, 0.0), Duration::from_millis(125));
    }
    #[test]
    fn RandomGeneratorBounds() {
        let mut S = 23;
        let A = RandomUnit(&mut S);
        let B = RandomUnit(&mut S);
        assert_ne!(A, B);
        for _ in 0..10000 {
            assert!((0.0..1.0).contains(&RandomUnit(&mut S)));
        }
    }
    #[test]
    fn MouseAndModifierBindings() {
        assert!(Matches(&[4], &[4]));
        assert!(Matches(&[4, 162], &[4, 162]));
        assert!(!Matches(&[4, 162], &[4]));
        assert!(!Matches(&[4], &[]));
    }
    fn Event(Key: u32, Down: bool, Pressed: Vec<u32>) -> KeyEvent {
        KeyEvent {
            Key,
            Down,
            Pressed,
            Position: POINT::default(),
            At: Instant::now(),
        }
    }
    #[test]
    fn HeldMouseStopsOnRelease() {
        let mut Armed = true;
        let Down = Event(4, true, vec![4]);
        assert_eq!(
            ActivationFor(&[4], &Down, true, false, false, &mut Armed),
            Activation::Start
        );
        assert_eq!(
            ActivationFor(&[4], &Down, true, true, false, &mut Armed),
            Activation::None
        );
        assert_eq!(
            ActivationFor(
                &[4],
                &Event(4, false, vec![]),
                true,
                true,
                false,
                &mut Armed
            ),
            Activation::Stop
        );
    }
    #[test]
    fn HeldChordStopsOnEitherRelease() {
        for (Key, Remaining) in [(4, vec![162]), (162, vec![4])] {
            let mut Armed = true;
            assert_eq!(
                ActivationFor(
                    &[4, 162],
                    &Event(Key, false, Remaining),
                    true,
                    true,
                    false,
                    &mut Armed
                ),
                Activation::Stop
            );
        }
    }
    #[test]
    fn ToggleDoesNotStopOnRelease() {
        let mut Armed = true;
        assert_eq!(
            ActivationFor(
                &[4],
                &Event(4, true, vec![4]),
                false,
                false,
                false,
                &mut Armed
            ),
            Activation::Start
        );
        assert_eq!(
            ActivationFor(
                &[4],
                &Event(4, false, vec![]),
                false,
                true,
                false,
                &mut Armed
            ),
            Activation::None
        );
        assert_eq!(
            ActivationFor(
                &[4],
                &Event(4, true, vec![4]),
                false,
                true,
                false,
                &mut Armed
            ),
            Activation::Stop
        );
    }
    #[test]
    fn StalePressCannotRestart() {
        let mut Armed = false;
        assert_eq!(
            ActivationFor(
                &[4],
                &Event(4, true, vec![4]),
                true,
                false,
                false,
                &mut Armed
            ),
            Activation::None
        );
        assert_eq!(
            ActivationFor(
                &[4],
                &Event(4, false, vec![]),
                true,
                false,
                false,
                &mut Armed
            ),
            Activation::None
        );
        assert_eq!(
            ActivationFor(
                &[4],
                &Event(4, true, vec![4]),
                true,
                false,
                false,
                &mut Armed
            ),
            Activation::Start
        );
    }
    #[test]
    fn RepeatAndDoubleClicks() {
        for (Random, Pattern) in [
            (false, TimingPattern::Independent),
            (true, TimingPattern::Independent),
            (true, TimingPattern::Correlated),
        ] {
            let Gate = Gate::New(1);
            let (Tx, _Rx) = mpsc::channel();
            let mut P = Profile::default();
            P.Millis = 1;
            P.Repeat = 3;
            P.Double = true;
            P.Random = Random;
            P.MinCps = 1000.0;
            P.MaxCps = 1000.0;
            P.TimingPattern = Pattern;
            let Job = Job {
                Profile: P,
                Playback: false,
                Epoch: 1,
            };
            let mut Count = 0;
            RunJob(&Job, &Gate, &Tx, |_, _| {
                Count += 1;
                Ok(())
            });
            assert_eq!(Count, 6);
        }
    }
    #[test]
    fn ScreenshotSettingsReachRequestedClickRate() {
        let Gate = Gate::New(1);
        let (Tx, _Rx) = mpsc::channel();
        let mut P = Profile::default();
        P.Millis = 1;
        P.Double = true;
        P.Random = true;
        P.MinCps = 20.0;
        P.MaxCps = 23.0;
        P.Ramp = true;
        P.StartCps = 15.0;
        P.RampSeconds = 1.0;
        P.Repeat = 45;
        let Start = Instant::now();
        let mut Times = Vec::new();
        RunJob(
            &Job {
                Profile: P,
                Playback: false,
                Epoch: 1,
            },
            &Gate,
            &Tx,
            |_, _| {
                Times.push(Start.elapsed().as_secs_f64());
                // Simulate input delivery work; it must not accumulate into the period.
                thread::sleep(Duration::from_millis(3));
                Ok(())
            },
        );
        assert_eq!(Times.len(), 90);
        let Steady = Times
            .iter()
            .copied()
            .filter(|T| *T >= 1.2)
            .collect::<Vec<_>>();
        let Cps = (Steady.len() - 1) as f64 / (Steady.last().unwrap() - Steady[0]);
        eprintln!("[PulseClick:TimingTest] Screenshot settings after ramp: {Cps:.2} emitted CPS (mock input sink)");
        assert!((19.0..24.0).contains(&Cps), "Measured {Cps:.2} CPS");
    }
    #[test]
    fn DeadlineSchedulingDoesNotAccumulateInputTime() {
        let Start = Instant::now();
        let Period = Duration::from_millis(20);
        assert_eq!(
            timing::NextDeadline(Start, Start + Duration::from_millis(5), Period),
            Start + Period
        );
        let Late = Start + Duration::from_millis(200);
        assert_eq!(timing::NextDeadline(Start, Late, Period), Late + Period);
        let Gate = Gate::New(1);
        let (Tx, _Rx) = mpsc::channel();
        let mut P = Profile::default();
        P.Millis = 20;
        P.Repeat = 50;
        let mut Times = Vec::new();
        RunJob(
            &Job {
                Profile: P,
                Playback: false,
                Epoch: 1,
            },
            &Gate,
            &Tx,
            |_, _| {
                Times.push(Instant::now());
                thread::sleep(Duration::from_millis(5));
                Ok(())
            },
        );
        let Rate = 49.0 / Times[49].duration_since(Times[0]).as_secs_f64();
        eprintln!("[PulseClick:TimingTest] Fixed 50 CPS with input overhead: {Rate:.2} emitted CPS (mock input sink)");
        assert!((45.0..52.0).contains(&Rate), "Measured {Rate:.2} CPS");
    }
    #[test]
    fn HighResolutionTimerCancelsDuringLongInterval() {
        let Gate = Arc::new(Gate::New(1));
        let Other = Gate.clone();
        let Worker = thread::spawn(move || {
            timing::PreciseWaiter::New()
                .unwrap()
                .WaitUntil(&Other, 1, Instant::now() + Duration::from_secs(60))
                .unwrap()
        });
        thread::sleep(Duration::from_millis(20));
        let Stopped = Instant::now();
        Gate.Cancel();
        assert!(!Worker.join().unwrap());
        assert!(Stopped.elapsed() < Duration::from_millis(100));
    }
    #[test]
    fn CancellationNeverWaitsForInputInjection() {
        // A Windows hook may need the cancelling thread while SendInput is in progress.
        // Emulate that dependency without installing hooks or sending real mouse input.
        for Playback in [false, true] {
            let Gate = Arc::new(Gate::New(1));
            let Other = Gate.clone();
            let (InFlight, Ready) = mpsc::channel();
            let (Cancelled, Acknowledged) = mpsc::channel();
            let CancelWorker = thread::spawn(move || {
                Ready.recv().unwrap();
                Other.Cancel();
                let _ = Cancelled.send(());
            });
            let (Tx, _Rx) = mpsc::channel();
            let mut P = Profile::default();
            P.Millis = 1;
            P.Repeat = 1;
            P.Recording = vec![RecordedClick {
                DelayMs: 1,
                X: 0,
                Y: 0,
                Button: 0,
            }];
            let mut WasResponsive = false;
            RunJob(
                &Job {
                    Profile: P,
                    Playback,
                    Epoch: 1,
                },
                &Gate,
                &Tx,
                |_, _| {
                    InFlight.send(()).unwrap();
                    WasResponsive = Acknowledged
                        .recv_timeout(Duration::from_millis(150))
                        .is_ok();
                    Ok(())
                },
            );
            CancelWorker.join().unwrap();
            assert!(
                WasResponsive,
                "Cancellation blocked inside the input callback (playback={Playback})"
            );
        }
    }
    #[test]
    fn CancellationInterruptsLongWait() {
        let Gate = Arc::new(Gate::New(1));
        let Other = Gate.clone();
        let Started = Instant::now();
        let Worker = thread::spawn(move || Other.Wait(1, Duration::from_secs(60)));
        thread::sleep(Duration::from_millis(20));
        Gate.Cancel();
        assert!(!Worker.join().unwrap());
        assert!(Started.elapsed() < Duration::from_secs(1));
    }
    #[test]
    fn PlaybackHonorsCoordinatesAndLimit() {
        let Gate = Gate::New(1);
        let (Tx, _Rx) = mpsc::channel();
        let mut P = Profile::default();
        P.Repeat = 2;
        P.Recording = vec![RecordedClick {
            DelayMs: 1,
            X: -5,
            Y: 33,
            Button: 2,
        }];
        let mut Result = vec![];
        RunJob(
            &Job {
                Profile: P,
                Playback: true,
                Epoch: 1,
            },
            &Gate,
            &Tx,
            |B, P| {
                Result.push((B, P));
                Ok(())
            },
        );
        assert_eq!(Result, vec![(2, Some((-5, 33))); 2]);
    }
    #[test]
    fn InputFailureStopsWorker() {
        let Gate = Gate::New(1);
        let (Tx, Rx) = mpsc::channel();
        let mut P = Profile::default();
        P.Millis = 1;
        RunJob(
            &Job {
                Profile: P,
                Playback: false,
                Epoch: 1,
            },
            &Gate,
            &Tx,
            |_, _| Err("blocked".into()),
        );
        assert!(Rx
            .try_iter()
            .any(|E| matches!(E, EngineEvent::Failed(1, _))));
    }
    #[test]
    fn NativeControlsAndHeldFlow() {
        let _Guard = UI_TEST_LOCK.lock().unwrap_or_else(|P| P.into_inner());
        unsafe {
            // Exercise real HWND controls and the event loop logic without showing a window,
            // installing global hooks, writing profiles, or injecting any real input.
            let Instance = GetModuleHandleW(std::ptr::null());
            let Class = Wide("PulseClickHiddenTest");
            let Wc = WNDCLASSW {
                Style: 0,
                Proc: Some(WindowProc),
                ClsExtra: 0,
                WndExtra: 0,
                Instance,
                Icon: 0,
                Cursor: 0,
                Background: GetSysColorBrush(15),
                Menu: std::ptr::null(),
                ClassName: Class.as_ptr(),
            };
            assert_ne!(RegisterClassW(&Wc), 0);
            let Window = CreateWindowExW(
                0,
                Class.as_ptr(),
                Wide("Hidden test").as_ptr(),
                0x00ca0000,
                0,
                0,
                968,
                842,
                0,
                0,
                Instance,
                std::ptr::null(),
            );
            assert_ne!(Window, 0);
            let (InputTx, InputRx) = mpsc::channel();
            let (EngineTx, EngineRx) = mpsc::channel();
            let (JobTx, JobRx) = mpsc::channel();
            let Gate = Arc::new(Gate::New(0));
            let Font = CreateFontW(
                -17,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                Wide("Segoe UI").as_ptr(),
            );
            let Heading = CreateFontW(
                -26,
                0,
                0,
                0,
                650,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                Wide("Segoe UI").as_ptr(),
            );
            let Brush = CreateSolidBrush(appearance::BACKGROUND);
            let InputBrush = CreateSolidBrush(appearance::SURFACE);
            let mut State = App {
                PendingPlayback: false,
                SafetyRevision: 0,
                IgnoreInputsBefore: Instant::now(),
                InputAvailable: true,
                FocusChoices: vec![],
                Preferences: lifecycle::Preferences::default(),
                Tray: None,
                Updates: None,
                UpdateStaged: false,
                NextUpdateCheck: Instant::now() + Duration::from_secs(6 * 60 * 60),
                View: ViewMode::Simple,
                Controls: RefCell::new(Vec::new()),
                Window,
                Font,
                Heading,
                Small: Font,
                Brush,
                InputBrush,
                Profiles: vec![Profile::default()],
                Selected: 0,
                Keys: vec![4],
                Input: InputRx,
                Engine: EngineRx,
                Jobs: JobTx,
                Gate: Gate.clone(),
                Worker: None,
                Active: false,
                Playback: false,
                Epoch: 0,
                Count: 0,
                Emitted: 0,
                MeasuredCps: 0.0,
                Binding: None,
                BindingModifiers: vec![],
                Picking: None,
                Recording: None,
                LastRecord: Instant::now(),
                Recorded: vec![],
                Armed: true,
                LoadFailed: false,
            };
            State.Build();
            State.RefreshList();
            State.LoadProfile();
            assert_eq!(State.ReadProfile().unwrap(), Profile::default());
            APP = &mut State;
            State.ApplyView(ViewMode::Simple);
            assert_eq!(State.Get(VIEW), "Show advanced");
            preview::Render(Window, "TestResults/Compact.bmp");
            State.ApplyView(ViewMode::Advanced);
            assert_eq!(State.Get(VIEW), "Hide advanced");
            preview::Render(Window, "TestResults/Advanced.bmp");
            let Setup =
                setup::OpenWithVisibility(Window as _, setup::Mode::Install, false).unwrap();
            let TextOf = |Id| {
                let H = GetDlgItem(Setup as isize, Id);
                let mut B = [0u16; 512];
                let N = GetWindowTextW(H, B.as_mut_ptr(), 512);
                String::from_utf16_lossy(&B[..N as usize])
            };
            assert!(TextOf(setup::AUTOSTART).contains("sign in"));
            assert!(TextOf(setup::BACKGROUND).contains("system tray"));
            assert!(TextOf(setup::UPDATES).contains("automatically"));
            assert!(TextOf(setup::ALL_USERS).contains("all users"));
            SendMessageW(GetDlgItem(Setup as isize, setup::ALL_USERS), 0xf1, 1, 0);
            SendMessageW(Setup as isize, 0x111, setup::ALL_USERS as usize, 0);
            assert!(TextOf(405).contains("qck\\PulseClick"));
            assert!(TextOf(405).contains(&std::env::var("ProgramFiles").unwrap()));
            SendMessageW(GetDlgItem(Setup as isize, setup::ALL_USERS), 0xf1, 0, 0);
            SendMessageW(Setup as isize, 0x111, setup::ALL_USERS as usize, 0);
            assert!(TextOf(405).contains(&std::env::var("LOCALAPPDATA").unwrap()));
            preview::Render(Setup as isize, "TestResults/Installer.bmp");
            DestroyWindow(Setup as isize);
            // Buttons keep their full height in both layouts, and fit inside the client area.
            for View in [ViewMode::Simple, ViewMode::Advanced] {
                for C in State.Controls.borrow().iter() {
                    if matches!(
                        C.Id,
                        START
                            | STOP
                            | BIND
                            | VIEW
                            | SAVE
                            | NEW
                            | COPY
                            | DELETE
                            | RECORD
                            | PLAY
                            | PICK
                    ) {
                        if let Some((X, Y, W, H)) = C.RectFor(View) {
                            assert_eq!(H, 32);
                            assert!(X >= 0 && X + W <= 834);
                            assert!(Y + H <= if View == ViewMode::Simple { 535 } else { 797 });
                        }
                    }
                }
            }
            State.Select(MODE, 1);
            State.SetCheck(RANDOM, true);
            State.SetCheck(RAMP, true);
            State.Set(MINCPS, "6");
            State.Set(MAXCPS, "10");
            State.UpdateEnabled();
            assert_eq!(IsWindowEnabled(GetDlgItem(Window, MILLI)), 0);
            State.Keys = vec![6];
            State.Command(MODE, 1);
            assert!(State.Get(STATUS).contains("Mouse 5 clicks while held"));
            assert!(State.Get(START).contains("Hold Mouse 5"));
            State.Select(KIND, 1);
            State.Command(KIND, 1);
            assert!(State.Get(EFFECTIVE).contains("3.0-5.0 pairs/s"));
            State.Select(KIND, 0);
            State.Keys = vec![4];
            assert!(State.ReadProfile().unwrap().Held);
            State.Command(BIND, 0);
            State.Binding = Some(Instant::now());
            InputTx.send(Event(4, true, vec![4])).unwrap();
            State.Tick();
            assert_eq!(State.Keys, vec![4]);
            assert_eq!(State.Get(BIND), "Mouse 3 (middle)");
            State.Armed = true;
            InputTx.send(Event(4, true, vec![4])).unwrap();
            State.Tick();
            assert!(State.Active);
            let Job = JobRx.try_recv().unwrap();
            assert!(Job.Profile.Held && Job.Profile.Random && Job.Profile.Ramp);
            assert_eq!(Job.Profile.MinCps, 6.0);
            InputTx.send(Event(4, false, vec![])).unwrap();
            State.Tick();
            assert!(!State.Active);
            assert!(!Gate.Current(Job.Epoch));
            State.Armed = true;
            InputTx.send(Event(4, true, vec![4])).unwrap();
            State.Tick();
            assert!(State.Active);
            let Next = JobRx.try_recv().unwrap();
            assert_ne!(Next.Epoch, Job.Epoch);
            EngineTx.send(EngineEvent::Count(Next.Epoch, 5)).unwrap();
            EngineTx.send(EngineEvent::Finished(Next.Epoch)).unwrap();
            State.Tick();
            assert!(!State.Active);
            assert!(State.Get(STATUS).contains("Completed 5"));
            State.Set(MINCPS, "50");
            assert!(State.ReadProfile().is_err());
            State.Start(false);
            assert!(!State.Active);
            assert!(State.Get(STATUS).contains("Minimum CPS"));
            State.Set(MINCPS, "6");
            State.Start(false);
            assert!(State.Active);
            InputTx.send(Event(123, true, vec![123])).unwrap();
            State.Tick();
            assert!(!State.Active);
            assert!(State.Get(STATUS).contains("F12"));
            let Before = TEXT_WRITES.load(std::sync::atomic::Ordering::Relaxed);
            State.Active = true;
            for N in 0..100 {
                EngineTx.send(EngineEvent::Count(State.Epoch, N)).unwrap();
                State.Tick();
            }
            State.Active = false;
            let Writes = TEXT_WRITES.load(std::sync::atomic::Ordering::Relaxed) - Before;
            println!(
                "[PulseClick:Performance] Hidden status writes for 100 progress updates: {Writes}"
            );
            assert_eq!(Writes, 0, "Hidden sessions must not redraw their progress");

            // Advanced configuration remains the exact same profile in either view,
            // including after saving/reloading, and while a job is active.
            State.Select(STOP_KIND, 1);
            State.Set(TIMES, "17");
            State.SetCheck(FIXED, true);
            State.Set(POSX, "-300");
            State.Set(POSY, "400");
            State.Recorded = vec![RecordedClick {
                DelayMs: 123,
                X: -300,
                Y: 400,
                Button: 2,
            }];
            let Config = State.ReadProfile().unwrap();
            for View in [ViewMode::Simple, ViewMode::Advanced, ViewMode::Simple] {
                State.ApplyView(View);
                assert_eq!(State.ReadProfile().unwrap(), Config);
                let IsShown =
                    |Id| GetWindowLongW(GetDlgItem(Window, Id), -16) as u32 & 0x10000000 != 0;
                assert_eq!(IsShown(RAMP), View == ViewMode::Advanced);
                assert_eq!(IsShown(STOP_KIND), View == ViewMode::Advanced);
                assert_eq!(IsShown(ADVANCED_SUMMARY), View == ViewMode::Simple);
                assert!(IsShown(START) && IsShown(STOP) && IsShown(VIEW));
            }
            assert!(State.Get(ADVANCED_SUMMARY).contains("random 6–10 CPS"));
            assert!(State.Get(ADVANCED_SUMMARY).contains("stop after 17"));
            assert!(State.Get(ADVANCED_SUMMARY).contains("fixed (-300, 400)"));
            assert!(State.Store());
            assert_eq!(Decode(&Encode(&State.Profiles, 0)).unwrap().0[0], Config);
            State.LoadProfile();
            assert_eq!(State.View, ViewMode::Simple);
            assert_eq!(State.ReadProfile().unwrap(), Config);
            State.Start(false);
            assert!(State.Active);
            let Epoch = State.Epoch;
            let Count = State.Count;
            State.ApplyView(ViewMode::Advanced);
            State.ApplyView(ViewMode::Simple);
            assert!(State.Active && Gate.Current(Epoch));
            assert_eq!(State.Epoch, Epoch);
            assert_eq!(State.Count, Count);
            assert_eq!(State.ReadProfile().unwrap(), Config);
            State.Stop("Test finished");
            State.Select(TIMING_PATTERN, 1);
            State.Set(TIMING_MEMORY, "75");
            State.Command(TIMING_PATTERN, 1);
            let Pattern = State.ReadProfile().unwrap();
            assert_eq!(Pattern.TimingPattern, TimingPattern::Correlated);
            assert_eq!(Pattern.TimingMemory, 0.75);
            State.ApplyView(ViewMode::Simple);
            assert_eq!(State.ReadProfile().unwrap(), Pattern);
            assert!(State.Get(ADVANCED_SUMMARY).contains("correlated"));
            State.Profiles[0] = Pattern.clone();
            State.LoadProfile();
            assert_eq!(State.ReadProfile().unwrap(), Pattern);
            State.ApplyView(ViewMode::Advanced);
            preview::Render(Window, "TestResults/Correlated.bmp");
            State.ApplyView(ViewMode::Simple);
            State.Set(TIMING_MEMORY, "96");
            assert!(State.ReadProfile().is_err());
            State.Set(TIMING_MEMORY, "75");
            State.Select(STOP_KIND, 2);
            State.Set(DURATION, "30");
            State.SetCheck(FOCUS, true);
            State.FocusChoices = vec![("Minecraft".into(), "C:\\Games\\javaw.exe".into())];
            State.FillApplications();
            let Timed = State.ReadProfile().unwrap();
            assert_eq!(Timed.DurationSeconds, 30);
            assert_eq!(Timed.Repeat, 0);
            assert!(Timed.FocusEnabled);
            State.ApplyView(ViewMode::Simple);
            assert_eq!(State.ReadProfile().unwrap(), Timed);
            State.InputAvailable = false;
            State.Start(false);
            assert!(!State.Active);
            assert!(State.Get(STATUS).contains("monitoring is unavailable"));
            let Saved = State.Profiles[0].clone();
            let mut Personal = Profile {
                Random: true,
                TimingPattern: TimingPattern::Personal,
                ..Profile::default()
            };
            Personal.Rhythm.Training = vec![
                rhythm::Sample {
                    IntervalMs: 100.0,
                    HoldMs: 20.0
                };
                25
            ];
            Personal.Rhythm.Validation = Personal.Rhythm.Training.clone();
            State.Profiles[0] = Personal;
            State.LoadProfile();
            for Bad in ["", "0.5", "-1", "18446744073709551616"] {
                State.Set(MILLI, Bad);
                assert!(
                    State.ReadProfile().is_ok(),
                    "Disabled interval blocked personal mode: {Bad}"
                );
                State.SetCheck(RANDOM, false);
                assert!(State.ReadProfile().is_err());
                State.SetCheck(RANDOM, true);
            }
            State.Set(MILLI, "0");
            assert!(State.ReadProfile().is_ok());
            State.Profiles[0] = Saved;
            State.LoadProfile();
            // A view switch must not discard partially entered values or force validation.
            State.Set(MINCPS, "draft");
            State.ApplyView(ViewMode::Advanced);
            State.ApplyView(ViewMode::Simple);
            assert_eq!(State.Get(MINCPS), "draft");
            assert!(State.ReadProfile().is_err());
            APP = std::ptr::null_mut();
            DestroyWindow(Window);
            DeleteObject(Font);
            DeleteObject(Heading);
            DeleteObject(Brush);
            DeleteObject(InputBrush);
        }
    }
}
