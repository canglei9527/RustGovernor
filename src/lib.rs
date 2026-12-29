//! Refines RustGovernor's load-history approach: fast promotion, delayed release,
//! and a per-logical-CPU signal for workloads that saturate only one thread.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode { Economy, Performance }
#[derive(Clone, Copy, Debug)]
pub struct Sample { pub average: f32, pub peak: f32 }
impl Sample {
    pub fn from_cores(cores: &[f32]) -> Option<Self> {
        if cores.is_empty() || cores.iter().any(|v| !v.is_finite() || !(0.0..=100.0).contains(v)) { return None; }
        Some(Self { average: cores.iter().sum::<f32>() / cores.len() as f32, peak: cores.iter().copied().fold(0.0, f32::max) })
    }
}
#[derive(Debug)]
pub struct GovernorState { mode: Mode, heavy: u8, light: u8 }
impl GovernorState {
    pub fn new(mode: Mode) -> Self { Self { mode, heavy: 0, light: 0 } }
    pub fn mode(&self) -> Mode { self.mode }
    /// 2 consecutive high samples; 8 consecutive low samples. Mid-band holds state.
    pub fn observe(&mut self, s: Option<Sample>) -> Mode {
        let Some(s) = s else { self.mode=Mode::Performance; self.heavy=0; self.light=0; return self.mode; }; // Fail open toward performance.
        let high = s.average >= 78.0 || s.peak >= 93.0;
        let low = s.average <= 42.0 && s.peak <= 75.0;
        self.heavy = if high {self.heavy.saturating_add(1)} else {0};
        self.light = if low {self.light.saturating_add(1)} else {0};
        let next = match self.mode {
            Mode::Economy if self.heavy >= 2 => Mode::Performance,
            Mode::Performance if self.light >= 8 => Mode::Economy,
            _ => self.mode,
        };
        if self.mode != next {self.heavy=0; self.light=0; self.mode=next;}
        self.mode
    }
}
#[cfg(test)] mod tests {
    use super::*;
    fn s(avg:f32,peak:f32)->Option<Sample>{Some(Sample{average:avg,peak})}
    #[test] fn single_thread_promotes_at_12_percent(){let mut g=GovernorState::new(Mode::Economy); let x=Sample::from_cores(&[100.,0.,0.,0.,0.,0.,0.,0.]); assert_eq!(x.unwrap().average,12.5);assert_eq!(g.observe(x),Mode::Economy);assert_eq!(g.observe(x),Mode::Performance);}
    #[test] fn multithread_promotes(){let mut g=GovernorState::new(Mode::Economy);g.observe(s(80.,85.));assert_eq!(g.observe(s(80.,85.)),Mode::Performance);}
    #[test] fn short_spikes_do_not_promote(){let mut g=GovernorState::new(Mode::Economy);for _ in 0..10{assert_eq!(g.observe(s(20.,95.)),Mode::Economy);assert_eq!(g.observe(s(20.,60.)),Mode::Economy);}}
    #[test] fn release_requires_eight(){let mut g=GovernorState::new(Mode::Performance);for _ in 0..7{assert_eq!(g.observe(s(20.,60.)),Mode::Performance);}assert_eq!(g.observe(s(20.,60.)),Mode::Economy);}
    #[test] fn midband_resets_release(){let mut g=GovernorState::new(Mode::Performance);for _ in 0..7{g.observe(s(20.,60.));}g.observe(s(45.,80.));for _ in 0..7{assert_eq!(g.observe(s(20.,60.)),Mode::Performance);}}
    #[test] fn sustained_high_core_blocks_release(){let mut g=GovernorState::new(Mode::Performance);for _ in 0..20{assert_eq!(g.observe(s(20.,95.)),Mode::Performance);}}
    #[test] fn economy_increased_busy_percent_does_not_false_promote(){let mut g=GovernorState::new(Mode::Economy);for _ in 0..10 {assert_eq!(g.observe(s(66.56,70.83)),Mode::Economy);assert_eq!(g.observe(s(58.64,70.71)),Mode::Economy);}}
    #[test] fn sensor_failure_is_performance(){let mut g=GovernorState::new(Mode::Economy);assert_eq!(g.observe(None),Mode::Performance);assert!(Sample::from_cores(&[]).is_none());assert!(Sample::from_cores(&[f32::NAN]).is_none());}
}
