//! The window follows what the club's administration says while it is open (`Launcher::drain`).
use super::*;

impl Launcher {
    /// A club its administration closed, or a session it kept out, is seen at once: the Play
    /// page says why nothing starts, the servers this launcher hosts stop, and the game it
    /// started ends. When the administration opens the club again, playing is allowed again.
    pub(crate) fn follow_administration(&mut self, cx: &mut Context<Self>) {
        let said = horizon_launcher::club_state::said();
        if said == self.admin_said {
            return;
        }
        self.admin_said = said;
        self.reload_club();
        let kept_out = horizon_launcher::club_state::refusal().is_some();
        if kept_out && !self.admin_kept_out {
            // The launcher stays open: it still says who is at this computer.
            horizon_launcher::servers::stop_started();
            if let Some(game) = &mut self.client {
                game.kill();
            }
        }
        self.admin_kept_out = kept_out;
        cx.notify();
    }
}
