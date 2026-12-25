use super::*;

impl Desk {
    pub(crate) fn request_mix_action(&mut self, action: MixAction, ctx: &mut Context) {
        let dirty = self
            .mixer
            .editor
            .as_ref()
            .is_some_and(|e| e.closing.is_none() && e.saved != e.draft);
        let ask = match &action {
            MixAction::Toggle(list) if !self.mixes(list) => {
                self.playlist_sort_for(list, list == LIKED).key != PlaylistSort::Custom
            }
            MixAction::Toggle(list) => {
                dirty && self.mixer.editor.as_ref().is_some_and(|e| e.list == *list)
            }
            MixAction::Shuffle | MixAction::ShuffleList(..) => true,
            _ => dirty,
        };
        if ask {
            self.mixer.confirm = Some(action);
        } else {
            self.apply_mix_action(action, ctx);
        }
    }

    fn apply_mix_action(&mut self, action: MixAction, ctx: &mut Context) {
        if !matches!(
            action,
            MixAction::Shuffle | MixAction::ShuffleList(..) | MixAction::Toggle(_)
        ) {
            if let Some(e) = self.mixer.editor.take() {
                if e.saved != e.draft {
                    self.send_mix_edit(&e, false);
                }
                self.mixer.editor = Some(e);
            }
        }
        match action {
            MixAction::Shuffle => self.player.set_shuffle(true),
            MixAction::ShuffleList(name, uri, tracks, at) => {
                self.player.set_shuffle(true);
                self.start(&name, &uri, &tracks, at);
            }
            MixAction::Toggle(list) => {
                if self.mixer.editor.as_ref().is_some_and(|e| e.list == list) {
                    self.apply_mix_action(MixAction::Close, ctx);
                }
                self.toggle_mix(&list);
            }
            MixAction::Switch(list, songs) => {
                let saved = self.chosen(&list, &songs[0].uri, &songs[1].uri);
                let expanded = self
                    .mixer
                    .editor
                    .as_ref()
                    .is_some_and(|e| e.expanded && e.closing.is_none());
                self.v.pane = Pane::None;
                self.player.send(PlayerCommand::StopMixPreview);
                self.mixer.editor = Some(Editor::new(list, *songs, saved, ctx.time, expanded));
            }
            MixAction::ChangeSkin(skin) => {
                self.player.send(PlayerCommand::StopMixPreview);
                self.mixer.editor = None;
                self.set_skin(ctx, skin);
            }
            MixAction::Close
            | MixAction::Panel(_)
            | MixAction::ExpandPlayer
            | MixAction::FullScreen => {
                self.player.send(PlayerCommand::StopMixPreview);
                if let Some(e) = self.mixer.editor.as_mut() {
                    e.audition = None;
                    e.pending = None;
                    e.closing = Some(ctx.time);
                }
                match action {
                    MixAction::Panel(pane) => self.flip(pane),
                    MixAction::ExpandPlayer => self.expand_player(),
                    MixAction::FullScreen => self.full_screen(),
                    _ => {}
                }
            }
        }
    }

    pub(crate) fn mix_dialog(&mut self, ctx: &mut Context) {
        let Some(action) = self.mixer.confirm.as_ref() else {
            return;
        };
        let (title, body, cancel, accept) = match action {
            MixAction::Shuffle | MixAction::ShuffleList(..) => (
                "Mixed playlists sound better in order",
                "Some transitions may not play while in Shuffle.",
                "Turn off shuffle", "Shuffle anyway",
            ),
            MixAction::Toggle(list) if !self.mixes(list) => (
                "Mixing will change your current sort order",
                "If you continue and mix this playlist, your sort order will be changed to custom order.",
                "Cancel", "Continue",
            ),
            _ => (
                "Discard changes?",
                if matches!(action, MixAction::Toggle(_)) {
                    "If you turn Mix off now, you'll lose your changes."
                } else {
                    "If you go back now, you'll lose your changes."
                },
                "Keep editing", "Discard",
            ),
        };
        let screen = ctx.screen;
        let layer = ctx.layer(Id::new("mix-scrim"), Order::Modal);
        ctx.interact(Id::new("mix-block"), screen, screen, layer, Sense::Click);
        ctx.painter(layer, screen)
            .fill(screen, 0., Color::black(0.7));
        ctx.clear_focus_list();
        let area =
            Rect::from_center_size(screen.center(), vec2(screen.width().min(470.) - 24., 224.));
        let mut cancel_clicked = ctx.pressed_outside(area) || ctx.input.take_key(Key::Escape);
        let mut accepted = false;
        Panel::new("mix-confirm", area)
            .corner(10.)
            .padding(24.)
            .order(Order::Popup)
            .show(ctx, |ui| {
                ui.painter().fill(area, 10., Color::hex(0x282828));
                let a = ui.available();
                let heading = ui.layout_text(
                    tr(title),
                    &TextStyle::new(21.).weight(Weight::Bold).wrap(a.width()),
                );
                let detail = ui.layout_text(tr(body), &TextStyle::new(14.).wrap(a.width()));
                ui.painter().text(a.min, &heading, WHITE);
                ui.painter()
                    .text(a.min + vec2(0., heading.size.y + 10.), &detail, MUTED);
                let w = ui.ctx.measure(tr(accept), 14., Weight::Bold).x + 42.;
                let primary = rect(a.right() - w, a.bottom() - 44., w, 44.);
                let secondary = rect(a.left(), primary.top(), a.width() - w - 8., 44.);
                let (r, h) = hit(ui, "mix-cancel", secondary, tr(cancel));
                center(
                    ui,
                    secondary,
                    tr(cancel),
                    14.,
                    Weight::Bold,
                    MUTED.lerp(WHITE, h),
                );
                cancel_clicked |= r.clicked();
                accepted = green_button(ui, "mix-accept", primary, tr(accept), true);
            });
        if accepted || cancel_clicked {
            if let Some(action) = self.mixer.confirm.take().filter(|_| accepted) {
                self.apply_mix_action(action, ctx);
            }
            ctx.set_focus(None);
            ctx.request_repaint();
        }
    }

    pub(crate) fn mix_keys(&mut self, ctx: &mut Context) {
        if self.mixer.confirm.is_some() {
            return;
        }
        let Some(mut e) = self.mixer.editor.take() else {
            return;
        };
        let mut close = false;
        if ctx.input.take_key(Key::Escape) {
            if !ctx.close_popups() {
                if e.editing_curve.take().is_some() {
                    e.hover_curve = None;
                } else if e.expanded {
                    e.expanded = false;
                } else {
                    close = true;
                }
            }
            ctx.request_repaint();
        } else if !self.v.editing
            && !self.v.searching
            && !self.v.library_typing
            && e.closing.is_none()
        {
            ctx.input.keys.retain(|(key, m)| {
                match key {
                    Key::Char('z') if m.command => e.history(m.shift),
                    Key::Char('y') if m.command => e.history(true),
                    Key::Char('s') if m.command => {
                        if e.saved != e.draft && !e.is_dragging() {
                            self.commit_mix_draft(&mut e);
                        }
                    }
                    Key::Space if !m.command => {
                        if self.local.mix_preview.is_some() || e.audition.is_some() {
                            e.audition = None;
                            self.player.send(PlayerCommand::StopMixPreview);
                        } else {
                            e.audition = Some(Audition::Listen);
                        }
                    }
                    _ => return true,
                }
                false
            });
        }
        self.mixer.editor = Some(e);
        if close {
            self.request_mix_action(MixAction::Close, ctx);
        }
    }
}
