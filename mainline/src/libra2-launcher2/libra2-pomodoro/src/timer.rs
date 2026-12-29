//! Deadline-based timer. Polling, sleep and process lifetime never count time.
use serde_json::{json, Value};

#[derive(Clone, Debug)]
pub struct Now { pub wall: i64, pub boot: i64, pub boot_id: String, pub offset: i64 }
impl Now { pub fn day(&self) -> i64 { (self.wall + self.offset).div_euclid(86400) } }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase { Focus, Short, Long }
impl Phase {
    pub fn label(self) -> &'static str { match self { Self::Focus => "Focus", Self::Short => "Short break", Self::Long => "Long break" } }
    fn index(self) -> usize { match self { Self::Focus => 0, Self::Short => 1, Self::Long => 2 } }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status { Ready, Running, Paused, Done }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timer {
    pub phase: Phase,
    pub status: Status,
    pub minutes: [u32; 3],
    pub total: u32,
    pub left: u32,
    pub completed: u32,
    pub today: u32,
    pub day: i64,
    deadline_wall: i64,
    deadline_boot: i64,
    boot_id: String,
}
impl Timer {
    pub fn new(now: &Now) -> Self {
        Self { phase: Phase::Focus, status: Status::Ready, minutes: [25, 5, 15],
            total: 1500, left: 1500, completed: 0, today: 0, day: now.day(),
            deadline_wall: 0, deadline_boot: 0, boot_id: String::new() }
    }
    pub fn remaining(&self, now: &Now) -> u32 {
        if self.status != Status::Running { return self.left; }
        let seconds = if self.boot_id == now.boot_id {
            self.deadline_boot.saturating_sub(now.boot)
        } else { self.deadline_wall.saturating_sub(now.wall) };
        seconds.clamp(0, i64::from(self.total)) as u32
    }
    /// Returns true only for a durable transition, not a ticking second.
    pub fn tick(&mut self, now: &Now) -> bool {
        let mut changed = false;
        if self.day != now.day() { self.day = now.day(); self.today = 0; changed = true; }
        if self.status == Status::Running && self.remaining(now) == 0 {
            self.status = Status::Done;
            self.left = 0;
            if self.phase == Phase::Focus {
                self.completed = self.completed.saturating_add(1);
                // Attribute unattended completion to its actual local day.
                let ended = if self.boot_id == now.boot_id {
                    now.wall.saturating_sub(now.boot.saturating_sub(self.deadline_boot))
                } else { self.deadline_wall };
                if (ended + now.offset).div_euclid(86400) == now.day() {
                    self.today = self.today.saturating_add(1);
                }
            }
            changed = true;
        }
        changed
    }
    pub fn next(&self) -> Phase {
        if self.phase != Phase::Focus { Phase::Focus }
        else if self.completed > 0 && self.completed % 4 == 0 { Phase::Long }
        else { Phase::Short }
    }
    pub fn select(&mut self, phase: Phase) {
        self.phase = phase;
        self.reset();
    }
    pub fn reset(&mut self) {
        self.total = self.minutes[self.phase.index()] * 60;
        self.left = self.total;
        self.status = Status::Ready;
    }
    pub fn toggle(&mut self, now: &Now) {
        self.tick(now);
        if self.status == Status::Running {
            self.left = self.remaining(now);
            self.status = Status::Paused;
        } else {
            if self.status == Status::Done { self.select(self.next()); }
            self.deadline_wall = now.wall.saturating_add(i64::from(self.left));
            self.deadline_boot = now.boot.saturating_add(i64::from(self.left));
            self.boot_id = now.boot_id.clone();
            self.status = Status::Running;
        }
    }
    /// Duration preferences affect the current session only while ready,
    /// otherwise the next reset/start, never a running deadline.
    pub fn adjust(&mut self, index: usize, delta: i32) {
        if index >= 3 { return; }
        self.minutes[index] = (self.minutes[index] as i32 + delta).clamp(1, if index == 0 { 120 } else { 60 }) as u32;
        if self.status == Status::Ready && self.phase.index() == index { self.reset(); }
    }
    pub fn adjust_current(&mut self, delta: i32) {
        if self.status == Status::Ready { self.adjust(self.phase.index(), delta); }
    }
    pub fn clock(&self, now: &Now) -> String {
        let left = self.remaining(now);
        format!("{:02}:{:02}", left / 60, left % 60)
    }
    pub fn encode(&self) -> String {
        json!({"version":1,"phase":self.phase.index(),"status":match self.status {Status::Ready=>0,Status::Running=>1,Status::Paused=>2,Status::Done=>3},
            "minutes":self.minutes,"total":self.total,"left":self.left,"completed":self.completed,
            "today":self.today,"day":self.day,"wall":self.deadline_wall,"boot":self.deadline_boot,"boot_id":self.boot_id}).to_string()
    }
    pub fn decode(text: &str, now: &Now) -> Option<Self> {
        let v: Value = serde_json::from_str(text).ok()?;
        if v["version"].as_u64()? != 1 { return None; }
        let mut t = Self::new(now);
        t.phase = match v["phase"].as_u64()? {0=>Phase::Focus,1=>Phase::Short,2=>Phase::Long,_=>return None};
        t.status = match v["status"].as_u64()? {0=>Status::Ready,1=>Status::Running,2=>Status::Paused,3=>Status::Done,_=>return None};
        for i in 0..3 {
            t.minutes[i] = u32::try_from(v["minutes"][i].as_u64()?).ok()?;
            if !(1..=if i==0 {120} else {60}).contains(&t.minutes[i]) { return None; }
        }
        t.total = u32::try_from(v["total"].as_u64()?).ok()?;
        t.left = u32::try_from(v["left"].as_u64()?).ok()?;
        if t.total == 0 || t.total > 7200 || t.left > t.total { return None; }
        if t.status == Status::Done && t.left != 0 { return None; }
        if matches!(t.status, Status::Ready | Status::Paused) && t.left == 0 { return None; }
        t.completed = u32::try_from(v["completed"].as_u64()?).ok()?;
        t.today = u32::try_from(v["today"].as_u64()?).ok()?;
        t.day = v["day"].as_i64()?;
        t.deadline_wall = v["wall"].as_i64()?;
        t.deadline_boot = v["boot"].as_i64()?;
        t.boot_id = v["boot_id"].as_str()?.to_owned();
        Some(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn now(s: i64) -> Now { Now {wall: 864000+s, boot: s, boot_id:"boot-a".into(), offset:0} }
    #[test] fn pause_resume_does_not_lose_time() {
        let mut t=Timer::new(&now(0)); t.toggle(&now(10));
        t.toggle(&now(70)); assert_eq!(t.left,1440);
        assert_eq!(t.remaining(&now(500)),1440);
        t.toggle(&now(500)); assert_eq!(t.remaining(&now(560)),1380);
    }
    #[test] fn suspend_and_reopen_keep_deadline() {
        let mut t=Timer::new(&now(0));t.toggle(&now(0));
        let mut restored=Timer::decode(&t.encode(),&now(1200)).unwrap();
        assert_eq!(restored.remaining(&now(1200)),300);
        assert!(restored.tick(&now(2000)));assert_eq!(restored.today,1);
        assert!(!restored.tick(&now(3000)));assert_eq!(restored.completed,1);
        assert_eq!(restored.status,Status::Done);
    }
    #[test] fn wall_clock_change_cannot_lengthen_session_within_boot() {
        let mut t=Timer::new(&now(0));t.toggle(&now(0));
        let mut stamp=now(60);stamp.wall-=3600;
        assert_eq!(t.remaining(&stamp),1440);
        stamp.wall+=7200;assert_eq!(t.remaining(&stamp),1440);
    }
    #[test] fn reboot_uses_saved_wall_deadline() {
        let mut t=Timer::new(&now(0));t.toggle(&now(0));
        let mut stamp=now(600);stamp.boot_id="boot-b".into();stamp.boot=10;
        let restored=Timer::decode(&t.encode(),&stamp).unwrap();
        assert_eq!(restored.remaining(&stamp),900);
    }
    #[test] fn four_focus_sessions_lead_to_long_break() {
        let mut t=Timer::new(&now(0));
        for i in 1..=4 {t.select(Phase::Focus);t.toggle(&now(0));t.tick(&now(1500));
            assert_eq!(t.next(),if i==4 {Phase::Long}else{Phase::Short});}
        t.toggle(&now(2000));assert_eq!(t.phase,Phase::Long);assert_eq!(t.remaining(&now(2000)),900);
    }
    #[test] fn breaks_resets_and_switches_do_not_award_focus() {
        let mut t=Timer::new(&now(0));t.toggle(&now(0));t.reset();t.select(Phase::Short);
        t.toggle(&now(0));t.tick(&now(300));assert_eq!(t.completed,0);
    }
    #[test] fn old_completion_is_not_counted_today() {
        let mut t=Timer::new(&now(0));t.toggle(&now(0));t.tick(&now(86400));
        assert_eq!(t.today,0);assert_eq!(t.completed,1);
    }
    #[test] fn duration_changes_do_not_move_active_deadline() {
        let mut t=Timer::new(&now(0));t.toggle(&now(0));t.adjust(0,5);
        assert_eq!(t.remaining(&now(60)),1440);t.reset();assert_eq!(t.total,1800);
        t.adjust(0,-10000);assert_eq!(t.total,60);t.adjust(0,10000);assert_eq!(t.total,7200);
    }
    #[test] fn rejects_invalid_state_without_panicking() {
        assert!(Timer::decode("broken",&now(0)).is_none());
        let t=Timer::new(&now(0));assert_eq!(Timer::decode(&t.encode(),&now(0)).unwrap(),t);
        let bad=t.encode().replace("1500","4294967296");assert!(Timer::decode(&bad,&now(0)).is_none());
    }
}
