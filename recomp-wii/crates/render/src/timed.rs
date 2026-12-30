//! Pictures shown at even times where the system takes the time a picture is meant for (`VK_GOOGLE_display_timing`, on
//! Android). A game of 30 pictures a second hands them over every 33.4 ms and a phone's screen turns every 33.3: the
//! hand-overs drift across the screen's turns, and where they are near one, a picture some milliseconds early or late is
//! shown a turn too soon or too long. Here each picture is given the turn that follows the one before by as many turns as
//! the game takes for one, with room to be late, and that room is made anew only once it is used up.

use std::collections::VecDeque;

/// The least time from a picture's hand-over to the turn it is shown at, in nanoseconds: the card draws it and the
/// system puts the screen together. How long that takes is seen from the pictures that miss their turn: it begins at the
/// first and grows by [`MORE`] with each, up to the last.
const LEAST: [u64; 2] = [20_000_000, 45_000_000];
const MORE: u64 = 1_500_000;
/// How many hand-overs the game's pace is read from.
const PACE: usize = 9;

#[derive(Debug)]
pub(crate) struct Turns {
    /// The least time as it is now ([`LEAST`]).
    least: u64,
    /// A time the screen turned at, and the time between two turns.
    anchor: u64,
    refresh: u64,
    /// When the picture before was handed over, and the turn it was given.
    handed: u64,
    given: u64,
    gaps: VecDeque<u64>,
}

impl Default for Turns {
    fn default() -> Self {
        Turns { least: LEAST[0], anchor: 0, refresh: 0, handed: 0, given: 0, gaps: VecDeque::new() }
    }
}

impl Turns {
    /// A picture was wanted at `wanted` and shown at `actual`.
    pub(crate) fn shown(&mut self, wanted: u64, actual: u64) {
        if wanted != 0 && self.refresh != 0 && actual > wanted + self.refresh {
            self.least = (self.least + MORE).min(LEAST[1]);
        }
    }

    /// The screen turned at `anchor`, and does every `refresh` nanoseconds.
    pub(crate) fn seen(&mut self, anchor: u64, refresh: u64) {
        if refresh != self.refresh {
            (self.given, self.refresh) = (0, refresh);
        }
        self.anchor = anchor;
    }

    /// The time to ask for, for a picture handed over at `now`; `None` while the screen's turns are not known.
    pub(crate) fn give(&mut self, now: u64) -> Option<u64> {
        let gap = now.saturating_sub(std::mem::replace(&mut self.handed, now));
        if self.gaps.len() == PACE {
            self.gaps.pop_front();
        }
        self.gaps.push_back(gap);
        if self.refresh == 0 || self.anchor == 0 {
            return None;
        }
        let refresh = self.refresh;
        let mut sorted: Vec<u64> = self.gaps.iter().copied().collect();
        sorted.sort_unstable();
        let each = ((sorted[sorted.len() / 2] + refresh / 2) / refresh).clamp(1, 8);
        // The turn nearest to a time.
        let turn = |at: u64| {
            let from = at as i128 - self.anchor as i128 + refresh as i128 / 2;
            (self.anchor as i128 + from.div_euclid(refresh as i128) * refresh as i128) as u64
        };
        let even = turn(self.given + each * refresh);
        let room = even.saturating_sub(now);
        let fits = self.given != 0 && (self.least..self.least + 2 * refresh).contains(&room);
        // (Anew: with half a turn to a turn and a half of room, to drift either way.)
        self.given = if fits { even } else { turn(now + self.least + refresh) };
        // (It is shown at the first turn that is not before what was asked for.)
        Some(self.given - refresh / 2)
    }
}

#[cfg(target_os = "android")]
pub(crate) struct Timed {
    functions: ash::google::display_timing::Device,
    turns: std::sync::Mutex<(Turns, u64)>,
}

#[cfg(target_os = "android")]
impl Timed {
    pub(crate) fn new(instance: &ash::Instance, device: &ash::Device) -> Timed {
        Timed { functions: ash::google::display_timing::Device::new(instance, device), turns: Default::default() }
    }

    /// The time to ask for, for a picture of `swapchain` handed over now.
    pub(crate) fn give(&self, swapchain: ash::vk::SwapchainKHR) -> Option<u64> {
        let mut state = self.turns.lock().unwrap_or_else(|e| e.into_inner());
        let (turns, count) = &mut *state;
        // SAFETY: the swapchain is the one about to be presented to, and only from this thread.
        unsafe {
            if let Ok(past) = self.functions.get_past_presentation_timing(swapchain)
                && let Some(last) = past.iter().map(|p| p.actual_present_time).max().filter(|&at| at != 0)
                && let Ok(cycle) = self.functions.get_refresh_cycle_duration(swapchain)
            {
                turns.seen(last, cycle.refresh_duration);
                for p in &past {
                    turns.shown(p.desired_present_time, p.actual_present_time);
                }
            }
        }
        let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: fills the struct it is given.
        unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) };
        *count += 1;
        let given = turns.give(now.tv_sec as u64 * 1_000_000_000 + now.tv_nsec as u64);
        if matches!(*count, 120 | 1200 | 6000) {
            eprintln!("[render] pictures are given the screen's turns: {}, one every {:.2} ms, {:.1} ms ahead", given.is_some(), turns.refresh as f64 / 1e6, turns.least as f64 / 1e6);
        }
        given
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REFRESH: u64 = 16_666_667;

    /// The turns between the pictures of a game that hands them over every `every` nanoseconds, now and then `late` later.
    fn shown(every: u64, late: impl Fn(u64) -> u64, count: u64) -> Vec<u64> {
        let mut turns = Turns::default();
        turns.seen(1_000_000_000, REFRESH);
        let first_after = |at: u64| 1_000_000_000 + (at - 1_000_000_000).div_ceil(REFRESH) * REFRESH;
        let at: Vec<u64> = (0..count).map(|n| 2_000_000_000 + n * every + late(n)).map(|now| first_after(turns.give(now).unwrap())).collect();
        at.windows(2).map(|pair| (pair[1] - pair[0] + REFRESH / 2) / REFRESH).skip(20).collect()
    }

    #[test]
    fn a_game_of_30_pictures_a_second_is_shown_every_second_turn_though_it_drifts_and_trembles() {
        // Two minutes, 8 ms late now and then: a longer picture only where a turn has drifted by.
        let turns = shown(33_366_667, |n| (n * 7919 % 9) * 1_000_000, 3600);
        let odd = turns.iter().filter(|&&n| n != 2).count();
        assert!(odd <= 9, "{odd} of {}", turns.len());
        assert!(turns.iter().all(|n| (1..=3).contains(n)));
    }

    #[test]
    fn a_game_of_60_and_a_screen_of_120_work_as_well() {
        let odd = shown(16_683_333, |n| (n % 3) * 1_000_000, 3600).iter().filter(|&&n| n != 1).count();
        assert!(odd <= 9, "{odd}");
    }

    #[test]
    fn where_pictures_take_longer_to_the_screen_they_are_given_more_time_until_none_misses() {
        let mut turns = Turns::default();
        turns.seen(1_000_000_000, REFRESH);
        let first_after = |at: u64| 1_000_000_000 + (at - 1_000_000_000).div_ceil(REFRESH) * REFRESH;
        let mut at = Vec::new();
        for n in 0..3600u64 {
            let now = 2_000_000_000 + n * 33_366_667 + (n * 7919 % 7) * 1_000_000;
            let wanted = turns.give(now).unwrap();
            // Drawn and put together 26 to 32 ms after the hand-over.
            let actual = first_after(wanted.max(now + 26_000_000 + (n * 31 % 7) * 1_000_000));
            turns.shown(wanted, actual);
            at.push(actual);
        }
        let odd = at[600..].windows(2).filter(|pair| (pair[1] - pair[0] + REFRESH / 2) / REFRESH != 2).count();
        assert!(odd <= 9, "{odd}, {} ms", turns.least / 1_000_000);
        assert!(turns.least < LEAST[1]);
    }

    #[test]
    fn a_stall_starts_anew_and_nothing_is_given_before_the_turns_are_known() {
        let mut turns = Turns::default();
        assert_eq!(turns.give(5_000_000_000), None);
        turns.seen(5_000_000_000, REFRESH);
        let first = turns.give(5_033_000_000).unwrap();
        assert!(first > 5_033_000_000);
        let after = turns.give(6_000_000_000).unwrap();
        assert!((6_000_000_000 + LEAST[0] - REFRESH / 2..6_000_000_000 + LEAST[0] + 2 * REFRESH).contains(&after));
    }
}
