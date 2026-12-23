//! Editor panels: hierarchy/inspector, agent and Vibe panels, and the toolbar.

use super::*;

impl App {
    /// Build the full editor `DrawList`: toolbar + panels + gizmo handles +
    /// highlight marquee. Also wires toolbar button clicks to editor actions.
    pub(crate) fn build_editor_ui(&mut self) -> DrawList {
        self.poll_fix_responses();
        let layout = editor_layout(self.viewport_size);
        let input = UiInput {
            pointer: self.pointer,
            pointer_down: self.pointer_down,
            pointer_pressed: self.pointer_pressed,
            shift_held: self.shift_held(),
            text_entered: self
                .world
                .resource::<InputState>()
                .map(|i| i.text_entered.clone())
                .unwrap_or_default(),
        };

        // Feed typed keystrokes into the focused text field (pointer-only UI
        // bridge). The Highlight & Fix instruction field is the focus target.
        if self.editor.text_focus.as_deref() == Some("fix_instruction") {
            self.fix_instruction.push_str(&input.text_entered);
        }

        let mut draw: DrawList = Vec::new();

        // ---- Toolbar (interactive) ---------------------------------------
        draw.extend(self.build_toolbar(layout.toolbar, input.clone()));

        // ---- Hierarchy / inspector / asset panels (self-handling) ---------
        let shift_held = self.shift_held();
        draw.extend(hierarchy_panel(
            &self.world,
            &mut self.editor,
            input.clone(),
            layout.hierarchy,
            shift_held,
        ));
        draw.extend(inspector_panel(
            &mut self.world,
            &mut self.editor,
            input.clone(),
            layout.inspector,
        ));
        draw.extend(asset_browser_panel(
            &mut self.editor,
            input.clone(),
            layout.assets,
        ));

        // ---- Agent explainability log + telemetry scrubber ---------------
        draw.extend(self.draw_agent_panel(layout.agent_panel, input.clone()));

        // ---- Vibe GUI (Bézier curve editor) ------------------------------
        // Drive interaction each frame (immediate mode), then render the curve.
        self.editor.vibe.interact(
            layout.vibe,
            self.pointer,
            self.pointer_pressed,
            self.pointer_down,
        );
        draw.extend(self.draw_vibe_panel(layout.vibe));

        // ---- Gizmo handles for the current selection ----------------------
        if self.tool == ViewportTool::Gizmo {
            if let Some(sel) = self.editor.selected {
                if let Some((vp, _, _)) = self.camera_matrices() {
                    if let Some((sx, sy)) =
                        project_to_screen(self.selection_center(sel), vp, self.viewport_size)
                    {
                        draw.push(DrawCommand::Rect {
                            rect: Rect::from_min_size(
                                Vec2::new(sx as f32 - 6.0, sy as f32 - 6.0),
                                Vec2::new(12.0, 12.0),
                            ),
                            color: Color::rgb(0.2, 0.9, 0.3),
                            rounding: 2.0,
                        });
                    }
                }
            }
        }

        // ---- Highlight & Fix marquee -------------------------------------
        if self.tool == ViewportTool::Highlight {
            // The instruction text field (typed by the user, replaces the old
            // hardcoded literal). Focus is owned by `EditorState.text_focus` so
            // the pointer-only UI can route keystrokes from `UiInput.text_entered`.
            let mut ui = Ui::new(input.clone());
            ui.begin_panel(layout.instruction, Some("Highlight & Fix"));
            let focused = self.editor.text_focus.as_deref() == Some("fix_instruction");
            let resp = ui.text_input("Instruction", &self.fix_instruction, focused);
            if resp.clicked {
                self.editor.text_focus = if focused {
                    None
                } else {
                    Some("fix_instruction".to_string())
                };
            }
            ui.end_panel();
            draw.extend(ui.finish());

            if let Some(rect) = self.overlay.current_rect(self.viewport_size) {
                draw.push(DrawCommand::Rect {
                    rect: Rect::from_min_size(
                        Vec2::new(rect.x0 as f32, rect.y0 as f32),
                        Vec2::new(rect.width() as f32, rect.height() as f32),
                    ),
                    color: Color::rgba(0.2, 1.0, 0.4, 0.35),
                    rounding: 0.0,
                });
            }
        }

        // ---- Propose-mode ghost preview ----------------------------------
        // When a fix is pending accept/reject, draw a translucent ghost of the
        // highlighted region and offer Accept/Reject so a human can vet the
        // agent's action before it is recorded/applied.
        if let Some(req) = &self.pending_fix {
            let [x, y, w, h] = req.region;
            let px = x * self.viewport_size.0 as f32;
            let py = y * self.viewport_size.1 as f32;
            let pw = w * self.viewport_size.0 as f32;
            let ph = h * self.viewport_size.1 as f32;
            draw.push(DrawCommand::Rect {
                rect: Rect::from_min_size(Vec2::new(px, py), Vec2::new(pw, ph)),
                color: Color::rgba(1.0, 0.8, 0.2, 0.28),
                rounding: 0.0,
            });
        }

        // ---- Keyboard help overlay (toggled with `?`) -------------------
        if self.show_help {
            let (w, h) = (self.viewport_size.0 as f32, self.viewport_size.1 as f32);
            let area =
                Rect::from_min_size(Vec2::new(w * 0.2, h * 0.12), Vec2::new(w * 0.6, h * 0.76));
            let mut ui = Ui::new(input.clone());
            ui.begin_panel(area, Some("Keyboard & mouse  (? or Esc to close)"));
            for line in HELP_LINES {
                ui.label(line);
            }
            ui.end_panel();
            draw.extend(ui.finish());
        }

        draw
    }

    /// Build the agent explainability + telemetry-scrub panel: shows the live
    /// neural-material binding, a time-travel scrubber over recent telemetry
    /// frames, the last N recorded agent actions, and Accept/Reject for a
    /// pending "propose"-mode fix.
    pub(crate) fn draw_agent_panel(&mut self, area: Rect, input: UiInput) -> DrawList {
        let mut ui = Ui::new(input);
        ui.begin_panel(area, Some("Agent & Telemetry"));

        // Neural-material PBR binding status (the bound material's live frame).
        let bound = self.bindings.bindings_for(self.cube);
        match bound.first() {
            Some(b) => match self.neural.latest(&b.material_id) {
                Some(frame) => ui.label(&format!(
                    "neural '{}': {}x{} @{}ms",
                    b.material_id, frame.width, frame.height, frame.timestamp_ms
                )),
                None => ui.label(&format!("neural '{}': (waiting)", b.material_id)),
            },
            None => ui.label("(no neural binding)"),
        };

        // Telemetry time-travel scrubber over the ring buffer.
        let n = self.editor.telemetry_ring.len();
        ui.label(&format!("telemetry frames: {n}"));
        if n > 0 {
            let mut idx = self.scrub_index.unwrap_or(n - 1).min(n - 1) as f32;
            let changed = ui.slider("scrub", &mut idx, 0.0, (n - 1) as f32);
            if changed {
                self.scrub_index = Some(idx as usize);
            }
            if let Some(json) = self.editor.telemetry_ring.get(idx as usize) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(json) {
                    let ents = v["entities"].as_array().map(|a| a.len()).unwrap_or(0);
                    let tick = v["tick"].as_u64().unwrap_or(0);
                    ui.label(&format!("  tick {tick} · {ents} entities"));
                }
            }
        }

        ui.label("recent actions:");
        for a in self.editor.action_log.iter().rev().take(4) {
            let r = a.rationale.as_deref().unwrap_or("");
            ui.label(&format!("  [{}] {} — {}", a.tick, a.summary, r));
        }

        // Model status, then Accept/Reject for a reviewed proposal.
        if !self.fix_status.is_empty() {
            ui.label(&format!("fix: {}", self.fix_status));
        }
        if !self.proposed_commands.is_empty() {
            let accept = ui.button("Accept fix");
            if accept.clicked {
                let commands = std::mem::take(&mut self.proposed_commands);
                let rationale = self
                    .pending_fix
                    .as_ref()
                    .map(|r| r.prompt.clone())
                    .unwrap_or_default();
                self.apply_proposed(commands, rationale);
            }
            let reject = ui.button("Reject fix");
            if reject.clicked {
                self.reject_fix();
            }
        }

        ui.end_panel();
        ui.finish()
    }

    /// Render the Vibe GUI Bézier curve editor into a draw list for `area`.
    pub(crate) fn draw_vibe_panel(&self, area: Rect) -> DrawList {
        let mut draw: DrawList = Vec::new();
        draw.push(DrawCommand::Rect {
            rect: area,
            color: Color::rgba(0.12, 0.12, 0.14, 0.95),
            rounding: 3.0,
        });
        draw.push(DrawCommand::Text {
            pos: Vec2::new(area.min.x + 8.0, area.min.y + 4.0),
            text: "Vibe (gravity)".to_string(),
            color: Color::rgb(0.92, 0.92, 0.95),
            size: 14.0,
        });

        let plot = Rect::from_min_size(
            Vec2::new(area.min.x + 8.0, area.min.y + 24.0),
            Vec2::new(area.width() - 16.0, area.height() - 32.0),
        );
        draw.push(DrawCommand::Rect {
            rect: plot,
            color: Color::rgb(0.08, 0.08, 0.10),
            rounding: 2.0,
        });

        // The curve, drawn as a polyline of small squares.
        for p in self.editor.vibe.curve.polyline(40) {
            let s = normalized_to_screen(plot, p);
            draw.push(DrawCommand::Rect {
                rect: Rect::from_min_size(s, Vec2::new(2.0, 2.0)),
                color: Color::rgb(0.4, 0.9, 1.0),
                rounding: 0.0,
            });
        }
        // Draggable control-point handles.
        for r in self.editor.vibe.handle_rects(plot) {
            draw.push(DrawCommand::Rect {
                rect: r,
                color: Color::rgb(0.2, 0.9, 0.3),
                rounding: 2.0,
            });
        }

        let g = self.editor.vibe_binding.gravity(&self.editor.vibe.curve);
        draw.push(DrawCommand::Text {
            pos: Vec2::new(plot.min.x + 4.0, plot.max.y - 16.0),
            text: format!("gravity y = {:.2}", g.y),
            color: Color::rgb(0.9, 0.9, 0.6),
            size: 12.0,
        });
        draw
    }

    /// The world-space center of `entity` for gizmo handle placement.
    pub(crate) fn selection_center(&self, entity: Entity) -> Vec3 {
        self.world
            .get_component::<GlobalTransform>(entity)
            .map(|gt| gt.translation())
            .or_else(|| {
                self.world
                    .get_component::<Transform>(entity)
                    .map(|t| t.translation)
            })
            .unwrap_or(Vec3::ZERO)
    }

    /// Build the top toolbar and perform actions when its buttons are clicked.
    pub(crate) fn build_toolbar(&mut self, area: Rect, input: UiInput) -> DrawList {
        let mut ui = Ui::new(input);
        ui.begin_panel(area, Some("TPT Nova — Editor"));

        let mut enabled = self.editor_enabled;
        let _ = ui.checkbox("Editor", &mut enabled);
        if enabled != self.editor_enabled {
            self.editor_enabled = enabled;
        }

        let mode_label = match self.gizmo_mode {
            tpt_nova_editor::GizmoMode3D::Move => "Gizmo: Move",
            tpt_nova_editor::GizmoMode3D::Rotate => "Gizmo: Rotate",
            tpt_nova_editor::GizmoMode3D::Scale => "Gizmo: Scale",
        };
        let mode_resp = ui.button(mode_label);
        if mode_resp.clicked {
            self.gizmo_mode = match self.gizmo_mode {
                tpt_nova_editor::GizmoMode3D::Move => tpt_nova_editor::GizmoMode3D::Rotate,
                tpt_nova_editor::GizmoMode3D::Rotate => tpt_nova_editor::GizmoMode3D::Scale,
                tpt_nova_editor::GizmoMode3D::Scale => tpt_nova_editor::GizmoMode3D::Move,
            };
        }

        let tool_label = match self.tool {
            ViewportTool::Gizmo => "Tool: Gizmo",
            ViewportTool::Highlight => "Tool: Highlight",
        };
        let tool_resp = ui.button(tool_label);
        if tool_resp.clicked {
            self.tool = match self.tool {
                ViewportTool::Gizmo => ViewportTool::Highlight,
                ViewportTool::Highlight => ViewportTool::Gizmo,
            };
        }

        let mut playing = self.editor.playing;
        let play_label = if playing { "Pause" } else { "Play" };
        let play_resp = ui.button(play_label);
        if play_resp.clicked {
            playing = !playing;
            self.editor.playing = playing;
        }

        let undo_resp = ui.button("Undo");
        if undo_resp.clicked {
            self.editor.history.undo(&mut self.world);
        }
        let redo_resp = ui.button("Redo");
        if redo_resp.clicked {
            self.editor.history.redo(&mut self.world);
        }

        // "Propose" mode: a built Highlight & Fix request is shown as a ghost
        // preview with Accept/Reject instead of being applied immediately.
        let mut propose = self.propose_mode;
        let _ = ui.checkbox("Propose", &mut propose);
        if propose != self.propose_mode {
            self.propose_mode = propose;
            if !propose {
                self.pending_fix = None;
            }
        }

        // "Explain" packs the selected entity's component state (+ optional RAG
        // context) into a prompt-ready text block and writes it to a file for the
        // user to paste into a chat (the bespoke UI has no clipboard access).
        if ui.button("Explain").clicked {
            if let Some(e) = self.editor.selected {
                let text = tpt_nova_editor::explain_entity(&self.world, e, None);
                let path = std::env::temp_dir().join(format!("nova_explain_{e}.txt"));
                if let Err(err) = std::fs::write(&path, &text) {
                    log::warn!("explain write failed: {err}");
                } else {
                    log::info!("explained {e} -> {}", path.display());
                }
            }
        }

        if let Some(fix) = &self.last_fix {
            ui.label(&format!("fix: {} ent", fix.entity_ids.len()));
        } else {
            ui.label("keys: E edit · G gizmo · H highlight · P play · Ctrl+Z undo");
        }

        ui.end_panel();
        ui.finish()
    }
}

/// Lines shown by the `?` keyboard help overlay. Each one matches behaviour the
/// editor implements; keep them in step with `input.rs` and the toolbar.
const HELP_LINES: &[&str] = &[
    "?                 show or hide this help",
    "E                 toggle the editor panels",
    "G                 cycle gizmo mode: move / rotate / scale",
    "H                 toggle Highlight & Fix; drag a marquee in the viewport",
    "P                 play / pause the simulation",
    "Drag (Gizmo)      move the selected entity, or drag an inspector field",
    "Click             select an entity in the viewport or hierarchy",
    "Shift+click       add or remove an entity from the selection",
    "Mouse wheel       zoom the viewport",
    "Ctrl+Z            undo",
    "Ctrl+Shift+Z / Y  redo",
    "Esc               close this help, or clear the selection",
];
