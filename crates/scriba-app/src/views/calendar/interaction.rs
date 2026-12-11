//! Criar, abrir, mover e redimensionar itens do calendário.

use super::*;

impl CalendarView {
    /// O evento novo que o diálogo propõe para um dia.
    pub(super) fn proposal(&self, date: Date) -> Event {
        if self.mode == Mode::Month {
            return Event::new(When::Date(date));
        }
        Self::timed_proposal(date, 9 * 60, 10 * 60)
    }

    pub(super) fn timed_proposal(date: Date, start: i32, end: i32) -> Event {
        let mut event = Event::new(When::DateTime(date.to_datetime(time_at(start))));
        event.end = Some(if end >= DAY_MINUTES {
            When::DateTime(add_days(date, 1).to_datetime(Time::midnight()))
        } else {
            When::DateTime(date.to_datetime(time_at(end)))
        });
        event
    }

    pub(super) fn create(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        open_event_dialog(Target::New(event), window, cx);
    }

    /// Clique ou Enter num item: o evento abre no diálogo; a tarefa, na nota.
    pub(super) fn activate(&mut self, source: Source, window: &mut Window, cx: &mut Context<Self>) {
        match source {
            Source::Event(path) => {
                open_event_dialog(Target::Existing(path), window, cx);
            }
            Source::Task(_) => self.open_note(source, window, cx),
        }
    }

    pub(super) fn open_note(
        &mut self,
        source: Source,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.workspace
            .update(cx, |workspace, cx| match source {
                Source::Event(path) => workspace.open_at(&path, None, window, cx),
                Source::Task(key) => {
                    workspace.open_line(&key.path, key.line, None, window, cx);
                }
            })
            .ok();
    }

    pub(super) fn toggle_task(
        &mut self,
        key: &TaskKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = self.workspace.update(cx, |workspace, cx| {
            edit::edit_task(workspace, key, &TaskChange::Toggle, window, cx)
        });
        match result {
            Ok(Ok(applied)) => {
                if applied.unsupported_rule.is_some() {
                    notice(window, cx, "tasks.notice.rule");
                }
                if applied.delete_requested {
                    notice(window, cx, "tasks.notice.kept");
                }
            }
            Ok(Err(error)) => notice(window, cx, error.key()),
            Err(_) => {}
        }
        self.refresh(cx);
    }

    pub(super) fn change(
        &mut self,
        path: &VaultPath,
        change: impl FnOnce(&Event) -> Option<Event>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = self.workspace.update(cx, |workspace, cx| {
            change_event(workspace, path, change, window, cx)
        });
        if let Ok(Err(key)) = result {
            notice(window, cx, key);
        }
        self.refresh(cx);
    }

    /// Move ou redimensiona pelo teclado o evento escolhido.
    pub(super) fn nudge(
        &mut self,
        kind: DragKind,
        days: i64,
        minutes: i32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Source::Event(path)) = self.selected().map(|item| item.source) else {
            return;
        };
        let drag = Drag {
            kind,
            source: None,
            from_day: self.cursor,
            from_minute: 0,
            day: add_days(self.cursor, days),
            minute: minutes,
        };
        self.change(&path, |event| drag.apply(event), window, cx);
        if days != 0 {
            // A escolha acompanha o evento.
            self.cursor = drag.day;
            self.refresh(cx);
            self.entry = self
                .items(self.cursor)
                .iter()
                .position(|item| matches!(&item.source, Source::Event(known) if *known == path));
        }
    }

    pub(super) fn start_drag(
        &mut self,
        kind: DragKind,
        source: Option<Source>,
        day: Date,
        minute: i32,
        cx: &mut Context<Self>,
    ) {
        self.cursor = day;
        self.entry = source.as_ref().and_then(|source| {
            self.items(day)
                .iter()
                .position(|item| item.source == *source)
        });
        self.drag = Some(Drag {
            kind,
            source,
            from_day: day,
            from_minute: minute,
            day,
            minute,
        });
        cx.notify();
    }

    pub(super) fn drag_to(&mut self, day: Date, minute: i32, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.drag else {
            return;
        };
        let before = (drag.day, drag.minutes());
        drag.day = day;
        drag.minute = minute;
        if before != (drag.day, drag.minutes()) {
            self.refresh(cx);
        }
    }

    pub(super) fn finish_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        match (&drag.source, drag.kind) {
            (_, DragKind::Create) => self.create_from(&drag, window, cx),
            (Some(source), _) if !drag.moved() => {
                if drag.kind == DragKind::Move {
                    self.activate(source.clone(), window, cx);
                }
            }
            (Some(Source::Event(path)), _) => {
                let path = path.clone();
                self.change(&path, |event| drag.apply(event), window, cx);
            }
            // Tarefas não se arrastam: a data delas se muda no painel.
            _ => {}
        }
        self.refresh(cx);
    }

    pub(super) fn create_from(&mut self, drag: &Drag, window: &mut Window, cx: &mut Context<Self>) {
        let (first, last) = (drag.from_day.min(drag.day), drag.from_day.max(drag.day));
        if self.mode == Mode::Month {
            let mut event = Event::new(When::Date(first));
            event.end = (last > first).then_some(When::Date(last));
            return self.create(event, window, cx);
        }
        let (from, to) = (drag.from_minute, drag.minute);
        let (start, end) = if drag.minutes() == 0 {
            // Um clique: uma hora a partir do quarto de hora clicado.
            let start = (from - from.rem_euclid(15)).min(DAY_MINUTES - DEFAULT_LENGTH);
            (start, start + DEFAULT_LENGTH)
        } else {
            (snap(from.min(to)), snap(from.max(to)))
        };
        let event = Self::timed_proposal(drag.from_day, start, end);
        self.create(event, window, cx);
    }

    /// O minuto do dia sob a posição, na grade de horas.
    pub(super) fn minute_at(&self, position: Point<Pixels>) -> i32 {
        let top = self.grid.get().origin.y;
        let minutes = f32::from(position.y - top) / HOUR_HEIGHT * 60.;
        (minutes as i32).clamp(0, DAY_MINUTES)
    }
}
