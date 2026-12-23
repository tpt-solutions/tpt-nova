//! Pointer and keyboard input, the shortcut table and window-event dispatch.

use super::*;

impl App {
    /// Begin a pointer interaction (mouse-down) given the current window state.
    pub(crate) fn on_pointer_press(&mut self) {
        if !self.editor_enabled {
            return;
        }
        let layout = editor_layout(self.viewport_size);
        if layout.over_panel(self.pointer) {
            return; // let the panel UI consume the click
        }

        // Shift-click in the viewport toggles the entity into the multi-selection
        // instead of replacing it (mirrors the hierarchy panel behavior).
        let shift = self.shift_held();

        match self.tool {
            ViewportTool::Gizmo => {
                // Spawning: if an asset is selected in the browser, a viewport
                // click drops a new entity of that kind and selects it, so the
                // browser's `selected_asset` actually does something.
                if let Some(asset) = self.editor.selected_asset.clone() {
                    let e = self.world.spawn();
                    self.world
                        .add_component(e, Transform::from_translation(Vec3::ZERO));
                    self.world.add_component(
                        e,
                        Mesh {
                            kind: MeshKind::Cube,
                        },
                    );
                    self.world.add_component(e, GlobalTransform::identity());
                    self.editor.select(e);
                    log::info!("spawned asset '{asset}' as new entity");
                    return;
                }

                if let Some((vp, _, _)) = self.camera_matrices() {
                    let pick = self.pick_entity(vp, 40.0);
                    if shift {
                        // Shift-click is for multi-select, not a gizmo drag.
                        if let Some(e) = pick {
                            self.editor.toggle_select(e);
                        }
                        return;
                    }
                    if self.editor.selected.is_none() {
                        if let Some(e) = pick {
                            self.editor.select(e);
                        }
                    }
                    if let Some(sel) = self.editor.selected {
                        // Capture the pre-drag transform so the drag can be
                        // recorded into the undo history on release.
                        let before = self
                            .world
                            .get_component::<Transform>(sel)
                            .copied()
                            .unwrap_or_default();
                        self.gizmo_drag = Some((self.pointer, sel, before));
                    }
                }
            }
            ViewportTool::Highlight => {
                let (x, y) = (self.pointer.x as u32, self.pointer.y as u32);
                self.overlay.begin(x, y);
            }
        }
    }

    /// End a pointer interaction (mouse-up).
    pub(crate) fn on_pointer_release(&mut self) {
        // Record the completed gizmo drag into the undo history so 3D moves /
        // rotations / scales are undoable (previously the gizmo bypassed
        // `EditHistory::record`).
        if let Some((_start, entity, before)) = self.gizmo_drag.take() {
            if let Some(after) = self.world.get_component::<Transform>(entity).copied() {
                self.editor.history.record_transform(entity, before, after);
            }
        }
        if self.tool == ViewportTool::Highlight {
            let (x, y) = (self.pointer.x as u32, self.pointer.y as u32);
            self.overlay.drag(x, y);
            // Capture the marquee before `build_request` consumes the drag.
            let region = self.overlay.current_rect(self.viewport_size);
            if let Some((vp, _, _)) = self.camera_matrices() {
                if let Ok(mut req) = self.overlay.build_request(
                    &self.world,
                    vp,
                    self.viewport_size,
                    &self.fix_instruction,
                ) {
                    // Splat clouds are single entities holding many Gaussians: add
                    // the selected splat-subset ranges so the fix prompt is
                    // actionable at the data level, not just the entity level.
                    if let Some(region) = region {
                        let notes = self.splat_selection_notes(vp, region);
                        if !notes.is_empty() {
                            req.prompt.push_str("\nSplat selections:");
                            for note in notes {
                                req.prompt.push_str("\n  - ");
                                req.prompt.push_str(&note);
                            }
                        }
                    }
                    self.start_fix(req);
                }
            }
        }
    }

    /// Whether either Shift key is held, read from the input resource.
    pub(crate) fn shift_held(&self) -> bool {
        self.world.resource::<InputState>().is_some_and(|i| {
            i.is_key_down(KeyCode::ShiftLeft) || i.is_key_down(KeyCode::ShiftRight)
        })
    }

    /// Whether either Control key is held, read from the input resource.
    pub(crate) fn ctrl_held(&self) -> bool {
        self.world.resource::<InputState>().is_some_and(|i| {
            i.is_key_down(KeyCode::ControlLeft) || i.is_key_down(KeyCode::ControlRight)
        })
    }

    /// Handles a key press (the caller filters out releases).
    pub(crate) fn handle_key(&mut self, code: KeyCode) {
        // While the Highlight & Fix instruction field has focus, keystrokes edit
        // that string instead of driving editor shortcuts. Typed characters
        // arrive via `InputState.text_entered` (fed in `build_editor_ui`); here
        // we only handle the control keys (backspace to delete, Escape to
        // unfocus).
        if self.editor.text_focus.as_deref() == Some("fix_instruction") {
            match code {
                KeyCode::Backspace => {
                    self.fix_instruction.pop();
                }
                KeyCode::Escape => {
                    self.editor.text_focus = None;
                }
                _ => {}
            }
            return;
        }
        let ctrl = self.ctrl_held();
        let shift = self.shift_held();
        let ch = shortcut_name(code);
        if ctrl {
            match ch {
                Some("z") if shift => {
                    self.editor.history.redo(&mut self.world);
                }
                Some("z") => {
                    self.editor.history.undo(&mut self.world);
                }
                Some("y") => {
                    self.editor.history.redo(&mut self.world);
                }
                _ => {}
            }
            return;
        }
        // `?` is Shift+Slash; it toggles the keyboard help overlay.
        if code == KeyCode::Slash && shift {
            self.show_help = !self.show_help;
            return;
        }
        if shift {
            // Shortcuts are lowercase letters; Shift changes the character, so skip them.
            return;
        }
        match ch {
            Some("e") => self.editor_enabled = !self.editor_enabled,
            Some("g") => {
                self.gizmo_mode = match self.gizmo_mode {
                    tpt_nova_editor::GizmoMode3D::Move => tpt_nova_editor::GizmoMode3D::Rotate,
                    tpt_nova_editor::GizmoMode3D::Rotate => tpt_nova_editor::GizmoMode3D::Scale,
                    tpt_nova_editor::GizmoMode3D::Scale => tpt_nova_editor::GizmoMode3D::Move,
                };
            }
            Some("h") => {
                self.tool = match self.tool {
                    ViewportTool::Gizmo => ViewportTool::Highlight,
                    ViewportTool::Highlight => ViewportTool::Gizmo,
                };
            }
            Some("p") => self.editor.toggle_play(),
            Some("Escape") => {
                if self.show_help {
                    self.show_help = false;
                } else {
                    self.editor.clear_selection();
                }
            }
            _ => {}
        }
    }

    /// Applies one window event. Returns `true` when the app should exit.
    pub(crate) fn handle_window_event(&mut self, event: WindowEvent) -> bool {
        match event {
            WindowEvent::CloseRequested => return true,
            WindowEvent::Resized(size) => {
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.resize(size.width.max(1), size.height.max(1));
                }
                self.viewport_size = (size.width.max(1), size.height.max(1));
            }
            WindowEvent::KeyboardInput {
                state, key_code, ..
            } => {
                if let Some(input) = self.world.resource_mut::<InputState>() {
                    input.apply_event(&event);
                }
                if state == ElementState::Pressed {
                    self.handle_key(key_code);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = Vec2::new(position.x as f32, position.y as f32);
                if let Some(input) = self.world.resource_mut::<InputState>() {
                    input.apply_event(&event);
                }
            }
            WindowEvent::MouseInput { state, .. } => {
                let down = state == ElementState::Pressed;
                if down {
                    self.pointer_pressed = true;
                    self.pointer_down = true;
                    self.on_pointer_press();
                } else {
                    self.pointer_down = false;
                    self.on_pointer_release();
                }
                if let Some(input) = self.world.resource_mut::<InputState>() {
                    input.apply_event(&event);
                }
            }
            WindowEvent::MouseWheel { .. } | WindowEvent::Ime(_) => {
                if let Some(input) = self.world.resource_mut::<InputState>() {
                    input.apply_event(&event);
                }
            }
            _ => {}
        }
        false
    }
}

/// Name of a key for editor shortcuts. tpt-window reports physical keys, so
/// shortcuts follow QWERTY letter positions.
pub(crate) fn shortcut_name(code: KeyCode) -> Option<&'static str> {
    use KeyCode::*;
    Some(match code {
        A => "a",
        B => "b",
        C => "c",
        D => "d",
        E => "e",
        F => "f",
        G => "g",
        H => "h",
        I => "i",
        J => "j",
        K => "k",
        L => "l",
        M => "m",
        N => "n",
        O => "o",
        P => "p",
        Q => "q",
        R => "r",
        S => "s",
        T => "t",
        U => "u",
        V => "v",
        W => "w",
        X => "x",
        Y => "y",
        Z => "z",
        Escape => "Escape",
        _ => return None,
    })
}

/// The Highlight & Fix proposal flow. A request becomes a command batch from the model
/// (on a background thread) or from the offline heuristic. The batch is shown for review
/// first, and nothing changes the world until Accept.
impl App {
    /// Start a fix for `req`. With no model configured, the heuristic answers at once.
    pub(crate) fn start_fix(&mut self, req: tpt_nova_overlay::AiFixRequest) {
        self.proposed_commands.clear();
        self.fix_responses = None;
        self.pending_fix = Some(req.clone());
        match self.llm.clone() {
            None => match tpt_nova_agent_api::llm::fix_request_to_commands(&req) {
                Ok(commands) => self.on_proposal(commands),
                Err(err) => {
                    self.pending_fix = None;
                    self.fix_status = format!("no fix: {err}");
                }
            },
            Some(client) => self.ask_model(client, req),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn ask_model(
        &mut self,
        client: std::sync::Arc<dyn tpt_nova_agent_api::llm::LlmClient>,
        req: tpt_nova_overlay::AiFixRequest,
    ) {
        let (tx, rx) = std::sync::mpsc::channel();
        let name = client.name();
        std::thread::spawn(move || {
            let answer = tpt_nova_agent_api::llm::propose_fix(client.as_ref(), &req, "")
                .map_err(|e| e.to_string());
            // The receiver is dropped when the user rejects or starts another fix; ignore that.
            let _ = tx.send(answer);
        });
        self.fix_responses = Some(rx);
        self.fix_status = format!("asking {name}...");
    }

    /// The browser build has no blocking HTTP, so model calls are unavailable there.
    #[cfg(target_arch = "wasm32")]
    fn ask_model(
        &mut self,
        _client: std::sync::Arc<dyn tpt_nova_agent_api::llm::LlmClient>,
        _req: tpt_nova_overlay::AiFixRequest,
    ) {
        self.pending_fix = None;
        self.fix_status = "model calls need the desktop build".to_string();
    }

    /// Collect a finished model answer, if one has arrived. Runs once per frame and never
    /// waits, so a slow model cannot stall the editor.
    pub(crate) fn poll_fix_responses(&mut self) {
        let Some(rx) = self.fix_responses.as_ref() else {
            return;
        };
        let answer = match rx.try_recv() {
            Ok(answer) => answer,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Err("the request thread ended without an answer".to_string())
            }
        };
        self.fix_responses = None;
        match answer {
            Ok(commands) => self.on_proposal(commands),
            Err(err) => {
                self.pending_fix = None;
                self.fix_status = format!("model error: {err}");
            }
        }
    }

    /// A batch is ready. In review mode it waits for Accept; otherwise it is applied now.
    fn on_proposal(&mut self, commands: Vec<tpt_nova_agent_api::AgentCommand>) {
        self.fix_status = format!("proposal: {} command(s)", commands.len());
        if self.propose_mode {
            self.proposed_commands = commands;
        } else {
            let rationale = self
                .pending_fix
                .as_ref()
                .map(|r| r.prompt.clone())
                .unwrap_or_default();
            self.apply_proposed(commands, rationale);
        }
    }

    /// Apply a reviewed batch through the bounded command path, and record the transform
    /// changes so Ctrl+Z undoes them. If the batch fails part way, the transforms are put
    /// back to their state before the batch. Spawns are not undone.
    pub(crate) fn apply_proposed(
        &mut self,
        commands: Vec<tpt_nova_agent_api::AgentCommand>,
        rationale: String,
    ) {
        let before: Vec<(Entity, Transform)> = self
            .world
            .entities()
            .into_iter()
            .filter_map(|e| {
                self.world
                    .get_component::<Transform>(e)
                    .copied()
                    .map(|t| (e, t))
            })
            .collect();
        match tpt_nova_agent_api::apply_commands(&mut self.world, &commands) {
            Ok(()) => {
                for (e, b) in &before {
                    if let Some(a) = self.world.get_component::<Transform>(*e).copied() {
                        self.editor.history.record_transform(*e, *b, a);
                    }
                }
                let tick = self
                    .world
                    .resource::<TickResource>()
                    .map(|t| t.tick)
                    .unwrap_or(0);
                if let Some(req) = self.pending_fix.clone() {
                    self.last_fix = Some(req);
                }
                self.editor
                    .record_action("highlight & fix", Some(rationale), tick);
                self.fix_status = format!("applied {} command(s)", commands.len());
            }
            Err(err) => {
                for (e, b) in &before {
                    if self.world.has_component::<Transform>(*e) {
                        self.world.add_component(*e, *b);
                    }
                }
                self.fix_status = format!("not applied: {err}");
            }
        }
        self.pending_fix = None;
        self.proposed_commands.clear();
    }

    /// Discard the proposal and any request still in flight.
    pub(crate) fn reject_fix(&mut self) {
        self.pending_fix = None;
        self.proposed_commands.clear();
        self.fix_responses = None;
        self.fix_status = "rejected".to_string();
    }
}
