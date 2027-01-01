use crate::app::*;

pub(crate) const READY: &[&str] = &[
    "PlayPause",
    "ShuttleStop",
    "Split",
    "DeleteSelected",
    "Undo",
    "Redo",
    "Export",
];

impl VidShrinkApp {
    pub(in crate::app) fn dispatch_editor_command(
        &mut self,
        command: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        match command {
            "PlayPause" => self.toggle_editor_play(cx),
            "ShuttleStop" => {
                self.pause_editor_internal();
                cx.notify();
            }
            "Split" => self.split_at_playhead(cx),
            "DeleteSelected" => self.delete_selected_clip(cx),
            "Undo" => self.undo(cx),
            "Redo" => self.redo(cx),
            "Export" => self.start_editor_export(cx),
            _ => return false,
        }
        true
    }
}
