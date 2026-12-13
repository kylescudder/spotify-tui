use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Gauge, List, ListItem, ListState, Paragraph, Wrap},
};

use crate::{
    app::{AppState, ArtworkState, ConnectionState},
    artwork::ArtworkRenderer,
    browser::BrowserView,
    catalog::{CatalogItem, CatalogItemKind},
    config::Theme,
    home::{HomePage, HomeSectionStatus},
    onboarding::{OnboardingStage, OnboardingState},
};

pub fn render_onboarding(frame: &mut Frame, state: &OnboardingState, theme: &Theme) {
    let area = frame.area();
    let block = Block::new()
        .borders(Borders::ALL)
        .style(
            Style::default()
                .bg(theme.background())
                .fg(theme.foreground()),
        )
        .border_style(Style::default().fg(theme.border()))
        .title(
            Line::from(" Spotify TUI · setup ").style(
                Style::default()
                    .fg(theme.accent())
                    .add_modifier(Modifier::BOLD),
            ),
        );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.width < 52 || inner.height < 18 {
        render_compact_onboarding(frame, inner, state, theme);
        return;
    }

    let panel_width = inner.width.min(76);
    let panel = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Fill(1),
            Constraint::Length(panel_width),
            Constraint::Fill(1),
        ])
        .split(inner)[1];
    match state.stage() {
        OnboardingStage::Configure => render_configure_onboarding(frame, panel, state, theme),
        OnboardingStage::Authorize => render_authorize_onboarding(frame, panel, state, theme),
    }
}

fn render_configure_onboarding(
    frame: &mut Frame,
    area: Rect,
    state: &OnboardingState,
    theme: &Theme,
) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Length(1),
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Length(3),
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Fill(1),
            Constraint::Length(1),
        ])
        .margin(1)
        .split(area);

    frame.render_widget(
        Paragraph::new("SETUP  1 / 2").style(
            Style::default()
                .fg(theme.accent())
                .add_modifier(Modifier::BOLD),
        ),
        rows[0],
    );
    frame.render_widget(
        Paragraph::new("Connect Spotify search")
            .style(
                Style::default()
                    .fg(theme.foreground())
                    .add_modifier(Modifier::BOLD),
            )
            .alignment(Alignment::Center),
        rows[2],
    );
    frame.render_widget(
        Paragraph::new("Spotify requires a personal developer app for catalogue access.")
            .style(Style::default().fg(theme.muted()))
            .alignment(Alignment::Center),
        rows[3],
    );
    render_setup_instruction(
        frame,
        rows[5],
        "01",
        "Create an app at developer.spotify.com/dashboard",
        theme,
    );
    render_setup_instruction(
        frame,
        rows[6],
        "02",
        &format!("Add Redirect URI  {}", state.redirect_uri()),
        theme,
    );

    let input = format!("> {}█", state.client_id());
    frame.render_widget(
        Paragraph::new(input)
            .style(Style::default().fg(theme.foreground()))
            .block(
                Block::new()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(theme.accent()))
                    .title(" 03  Paste client ID "),
            ),
        rows[7],
    );
    frame.render_widget(
        Paragraph::new(format!("Saves to {}", state.config_path().display()))
            .style(Style::default().fg(theme.muted()))
            .wrap(Wrap { trim: true }),
        rows[8],
    );
    frame.render_widget(
        Paragraph::new(
            state
                .error()
                .unwrap_or("No client secret is requested or stored."),
        )
        .style(Style::default().fg(if state.error().is_some() {
            theme.error()
        } else {
            theme.muted()
        }))
        .wrap(Wrap { trim: true }),
        rows[9],
    );
    frame.render_widget(
        Paragraph::new(fit_hints(
            &[
                (3, "Enter save & continue"),
                (1, "Ctrl-U clear"),
                (2, "Esc quit"),
            ],
            "  ·  ",
            rows[11].width,
        ))
        .style(Style::default().fg(theme.muted()))
        .alignment(Alignment::Center),
        rows[11],
    );
}

fn render_authorize_onboarding(
    frame: &mut Frame,
    area: Rect,
    state: &OnboardingState,
    theme: &Theme,
) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Length(1),
            Constraint::Length(5),
            Constraint::Length(2),
            Constraint::Length(3),
            Constraint::Length(2),
            Constraint::Fill(1),
            Constraint::Length(1),
        ])
        .margin(1)
        .split(area);

    frame.render_widget(
        Paragraph::new("SETUP  2 / 2").style(
            Style::default()
                .fg(theme.accent())
                .add_modifier(Modifier::BOLD),
        ),
        rows[0],
    );
    frame.render_widget(
        Paragraph::new("Authorize your account")
            .style(
                Style::default()
                    .fg(theme.foreground())
                    .add_modifier(Modifier::BOLD),
            )
            .alignment(Alignment::Center),
        rows[2],
    );
    frame.render_widget(
        Paragraph::new("A browser will ask Spotify for playback and library access.")
            .style(Style::default().fg(theme.muted()))
            .alignment(Alignment::Center),
        rows[3],
    );
    let checklist = Text::from(vec![
        Line::from(vec![
            Span::styled("  ✓  ", Style::default().fg(theme.accent())),
            Span::styled("Client ID saved", Style::default().fg(theme.foreground())),
        ]),
        Line::from(vec![
            Span::styled("  →  ", Style::default().fg(theme.warning())),
            Span::styled(
                "Approve in Spotify",
                Style::default().fg(theme.foreground()),
            ),
        ]),
        Line::from(vec![
            Span::styled("  ○  ", Style::default().fg(theme.muted())),
            Span::styled("Token saved locally", Style::default().fg(theme.muted())),
        ]),
    ]);
    frame.render_widget(
        Paragraph::new(checklist)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true }),
        rows[5],
    );
    frame.render_widget(
        Paragraph::new(
            state
                .error()
                .unwrap_or("The token stays on this device and refreshes automatically."),
        )
        .style(Style::default().fg(if state.error().is_some() {
            theme.error()
        } else {
            theme.muted()
        }))
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: true }),
        rows[6],
    );
    frame.render_widget(
        Paragraph::new("Enter  Open Spotify")
            .style(
                Style::default()
                    .fg(theme.background())
                    .bg(theme.accent())
                    .add_modifier(Modifier::BOLD),
            )
            .alignment(Alignment::Center)
            .block(
                Block::new()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(theme.accent())),
            ),
        rows[7],
    );
    frame.render_widget(
        Paragraph::new(format!("Config  {}", state.config_path().display()))
            .style(Style::default().fg(theme.muted()))
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true }),
        rows[8],
    );
    frame.render_widget(
        Paragraph::new("Enter continue  ·  e edit client ID  ·  q quit")
            .style(Style::default().fg(theme.muted()))
            .alignment(Alignment::Center),
        rows[10],
    );
}

fn render_setup_instruction(
    frame: &mut Frame,
    area: Rect,
    number: &str,
    instruction: &str,
    theme: &Theme,
) {
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                format!(" {number}  "),
                Style::default()
                    .fg(theme.accent())
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                instruction.to_owned(),
                Style::default().fg(theme.foreground()),
            ),
        ]))
        .wrap(Wrap { trim: true }),
        area,
    );
}

fn render_compact_onboarding(
    frame: &mut Frame,
    area: Rect,
    state: &OnboardingState,
    theme: &Theme,
) {
    let text = match state.stage() {
        OnboardingStage::Configure => Text::from(vec![
            Line::from("SETUP 1 / 2").style(
                Style::default()
                    .fg(theme.accent())
                    .add_modifier(Modifier::BOLD),
            ),
            Line::from("Create a Spotify developer app, then add:")
                .style(Style::default().fg(theme.foreground())),
            Line::from(state.redirect_uri()).style(Style::default().fg(theme.warning())),
            Line::from(format!("Client ID > {}█", state.client_id()))
                .style(Style::default().fg(theme.foreground())),
            Line::from(state.error().map_or_else(
                || {
                    fit_hints(
                        &[(3, "Enter continue"), (1, "Ctrl-U clear"), (2, "Esc quit")],
                        HINT_SEPARATOR,
                        area.width,
                    )
                },
                str::to_owned,
            ))
            .style(Style::default().fg(if state.error().is_some() {
                theme.error()
            } else {
                theme.muted()
            })),
        ]),
        OnboardingStage::Authorize => Text::from(vec![
            Line::from("SETUP 2 / 2").style(
                Style::default()
                    .fg(theme.accent())
                    .add_modifier(Modifier::BOLD),
            ),
            Line::from("Client ID saved. Authorize Spotify to create the local token.")
                .style(Style::default().fg(theme.foreground())),
            Line::from(state.error().map_or_else(
                || {
                    fit_hints(
                        &[
                            (3, "Enter open Spotify"),
                            (1, "e edit client ID"),
                            (2, "q quit"),
                        ],
                        HINT_SEPARATOR,
                        area.width,
                    )
                },
                str::to_owned,
            ))
            .style(Style::default().fg(if state.error().is_some() {
                theme.error()
            } else {
                theme.muted()
            })),
        ]),
    };
    frame.render_widget(
        Paragraph::new(text)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true }),
        area,
    );
}

pub fn render(
    frame: &mut Frame,
    state: &AppState,
    theme: &Theme,
    artwork_renderer: &mut ArtworkRenderer,
) {
    let area = frame.area();
    let block = Block::new()
        .borders(Borders::ALL)
        .style(
            Style::default()
                .bg(theme.background())
                .fg(theme.foreground()),
        )
        .border_style(Style::default().fg(theme.border()))
        .title(
            Line::from(" Spotify TUI ").style(
                Style::default()
                    .fg(theme.accent())
                    .add_modifier(Modifier::BOLD),
            ),
        );
    let inner = block.inner(area);

    frame.render_widget(block, area);

    if matches!(state.browser().view(), BrowserView::Home) {
        render_home(frame, inner, state, theme, artwork_renderer);
        return;
    }

    if !matches!(state.browser().view(), BrowserView::Closed) {
        render_browser(
            frame,
            inner,
            state.browser(),
            state.catalog_artwork(),
            theme,
            artwork_renderer,
        );
        return;
    }

    if let Some(playback) = state.playback()
        && matches!(state.connection(), ConnectionState::Connected)
    {
        render_playback(frame, inner, state, playback, theme, artwork_renderer);
    } else {
        render_connection_state(frame, inner, state, theme);
    }
}

fn render_connection_state(
    frame: &mut Frame,
    area: ratatui::layout::Rect,
    state: &AppState,
    theme: &Theme,
) {
    let content_area = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Fill(1),
            Constraint::Length(3),
            Constraint::Fill(1),
        ])
        .margin(1)
        .split(area)[1];

    let text = Text::from(vec![
        Line::from(status_text(state)).style(
            Style::default()
                .fg(status_color(state, theme))
                .add_modifier(Modifier::BOLD),
        ),
        Line::from(help_text(state)).style(Style::default().fg(theme.muted())),
    ]);

    frame.render_widget(
        Paragraph::new(text)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true }),
        content_area,
    );
}

fn render_playback(
    frame: &mut Frame,
    area: ratatui::layout::Rect,
    state: &AppState,
    playback: &crate::app::PlaybackState,
    theme: &Theme,
    artwork_renderer: &mut ArtworkRenderer,
) {
    let compact = area.height < 16 || area.width < 60;
    let (status_area, progress_area, help_area) = if compact {
        let layout = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Fill(1),
                Constraint::Length(3),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Fill(1),
                Constraint::Length(1),
            ])
            .margin(1)
            .split(area);
        render_metadata(frame, layout[1], playback, theme, true);
        (layout[2], layout[3], layout[5])
    } else {
        let layout = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Fill(1),
                Constraint::Length(1),
                Constraint::Length(3),
                Constraint::Length(0),
                Constraint::Length(1),
            ])
            .margin(1)
            .split(area);
        let stage = now_playing_stage(layout[0]);
        let columns = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(stage.artwork_width),
                Constraint::Length(2),
                Constraint::Fill(1),
            ])
            .split(stage.area);
        render_artwork(frame, columns[0], state.artwork(), theme, artwork_renderer);
        let metadata_area = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Fill(1),
                Constraint::Length(5),
                Constraint::Fill(1),
            ])
            .split(columns[2])[1];
        render_metadata(frame, metadata_area, playback, theme, false);
        (layout[1], layout[2], layout[4])
    };

    let volume = if playback.volume().is_finite() {
        playback.volume().clamp(0.0, 1.0)
    } else {
        0.0
    };
    let status = format!(
        "{}  •  Volume {:.0}%",
        playback.status().to_string().to_ascii_uppercase(),
        volume * 100.0
    );
    frame.render_widget(
        Paragraph::new(status)
            .style(Style::default().fg(status_color_for_playback(playback, theme)))
            .alignment(Alignment::Center),
        status_area,
    );

    let position = playback.position_at(std::time::Instant::now());
    let duration = playback.track().duration;
    let ratio = duration.map_or(0.0, |duration| {
        if duration.is_zero() {
            0.0
        } else {
            position.as_secs_f64() / duration.as_secs_f64()
        }
    });
    let label = duration.map_or_else(
        || format_duration(position),
        |duration| {
            format!(
                "{} / {}",
                format_duration(position),
                format_duration(duration)
            )
        },
    );
    let gauge = Gauge::default()
        .gauge_style(
            Style::default()
                .fg(theme.accent())
                .bg(theme.border())
                .add_modifier(Modifier::BOLD),
        )
        .ratio(ratio.clamp(0.0, 1.0))
        .label(label);
    frame.render_widget(
        if compact {
            gauge
        } else {
            gauge.block(
                Block::new()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(theme.border())),
            )
        },
        progress_area,
    );

    let help = fit_hints(
        &[
            (6, "v queue"),
            (7, "/ search"),
            (1, "H home"),
            (5, "A artist"),
            (4, "b album"),
            (3, "Space play/pause"),
            (2, "p/n track"),
            (8, "q quit"),
        ],
        HINT_SEPARATOR,
        help_area.width,
    );
    frame.render_widget(
        Paragraph::new(help)
            .style(Style::default().fg(theme.muted()))
            .alignment(Alignment::Center),
        help_area,
    );
}

fn render_home(
    frame: &mut Frame,
    area: Rect,
    state: &AppState,
    theme: &Theme,
    artwork_renderer: &mut ArtworkRenderer,
) {
    let home = state.browser().home();
    let selected = state.browser().home_selected();
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Fill(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .margin(1)
        .split(area);
    let heading = Text::from(vec![
        Line::from("Home").style(
            Style::default()
                .fg(theme.accent())
                .add_modifier(Modifier::BOLD),
        ),
        Line::from("Recent plays, new releases, and your library")
            .style(Style::default().fg(theme.muted())),
    ]);
    frame.render_widget(Paragraph::new(heading).wrap(Wrap { trim: true }), layout[0]);

    let list_area = catalog_list_area(
        frame,
        layout[1],
        home.artwork_url(selected).is_some(),
        state.catalog_artwork(),
        theme,
        artwork_renderer,
    );
    let (rows, selected_row) = home_rows(home, selected, theme);
    let list = List::new(rows)
        .highlight_symbol("› ")
        .highlight_style(catalog_highlight_style(theme))
        .scroll_padding(1);
    let mut list_state = ListState::default().with_selected(selected_row);
    frame.render_stateful_widget(list, list_area, &mut list_state);

    frame.render_widget(
        state
            .browser()
            .queue_status()
            .map_or_else(
                || home_now_playing(state, theme),
                |status| {
                    Paragraph::new(status.to_owned()).style(Style::default().fg(theme.accent()))
                },
            )
            .alignment(Alignment::Center),
        layout[2],
    );

    let help = fit_hints(
        &[
            (7, "j/k"),
            (6, "Enter open/play"),
            (5, "Q queue"),
            (4, "v queue"),
            (2, "Space pause"),
            (3, "/ search"),
            (1, "R refresh"),
            (8, "Esc player"),
        ],
        HINT_SEPARATOR,
        layout[3].width,
    );
    frame.render_widget(
        Paragraph::new(help)
            .style(Style::default().fg(theme.muted()))
            .alignment(Alignment::Center),
        layout[3],
    );
}

fn home_rows(
    home: &HomePage,
    selected: usize,
    theme: &Theme,
) -> (Vec<ListItem<'static>>, Option<usize>) {
    let mut rows = Vec::new();
    let mut selected_row = None;
    let mut item_index = 0;
    for section in home.sections() {
        if !rows.is_empty() {
            rows.push(ListItem::new(""));
        }
        let title = if *section.status() == HomeSectionStatus::Loading {
            format!("{} · loading…", section.kind().title())
        } else {
            section.kind().title().to_owned()
        };
        rows.push(ListItem::new(
            Line::from(title).style(
                Style::default()
                    .fg(theme.accent())
                    .add_modifier(Modifier::BOLD),
            ),
        ));
        if let HomeSectionStatus::Notice(notice) = section.status() {
            rows.push(ListItem::new(
                Line::from(notice.clone()).style(Style::default().fg(theme.warning())),
            ));
        }
        for item in section.items() {
            if item_index == selected {
                selected_row = Some(rows.len());
            }
            rows.push(catalog_list_item(item, theme));
            item_index += 1;
        }
        if section.items().is_empty() && *section.status() == HomeSectionStatus::Ready {
            rows.push(ListItem::new(
                Line::from(section.kind().empty_message())
                    .style(Style::default().fg(theme.muted())),
            ));
        }
    }
    (rows, selected_row)
}

fn home_now_playing(state: &AppState, theme: &Theme) -> Paragraph<'static> {
    let Some(playback) = state
        .playback()
        .filter(|_| matches!(state.connection(), ConnectionState::Connected))
    else {
        return Paragraph::new(status_text(state))
            .style(Style::default().fg(status_color(state, theme)));
    };
    let status = playback.status().to_string().to_ascii_uppercase();
    let title = playback.track().title.as_deref().unwrap_or("Unknown track");
    let summary = if playback.track().artists.is_empty() {
        format!("{status} · {title}")
    } else {
        format!(
            "{status} · {title} — {}",
            playback.track().artists.join(", ")
        )
    };
    Paragraph::new(summary).style(Style::default().fg(status_color_for_playback(playback, theme)))
}

fn catalog_list_item(item: &CatalogItem, theme: &Theme) -> ListItem<'static> {
    let tag = match item.kind() {
        CatalogItemKind::Artist => "[Artist]",
        CatalogItemKind::Album => "[Album]",
        CatalogItemKind::Track => "[Track]",
        CatalogItemKind::Playlist => "[Playlist]",
    };
    let mut spans = vec![
        Span::styled(format!("{tag:<11}"), Style::default().fg(theme.muted())),
        Span::styled(
            item.name().to_owned(),
            Style::default().fg(theme.foreground()),
        ),
    ];
    if !item.detail().is_empty() {
        spans.push(Span::styled(
            format!(" — {}", item.detail()),
            Style::default().fg(theme.muted()),
        ));
    }
    ListItem::new(Line::from(spans))
}

fn catalog_highlight_style(theme: &Theme) -> Style {
    Style::default()
        .fg(theme.accent())
        .bg(theme.border())
        .add_modifier(Modifier::BOLD)
}

fn render_queue(frame: &mut Frame, area: Rect, queue: &crate::queue::QueueState, theme: &Theme) {
    let layout = Layout::vertical([
        Constraint::Length(2),
        Constraint::Length(3),
        Constraint::Min(1),
        Constraint::Length(3),
        Constraint::Length(2),
    ])
    .margin(1)
    .split(area);
    let snapshot = queue.snapshot.as_ref();
    let editable = snapshot.is_some_and(|s| s.editable);
    let title = if editable {
        "Queue — added tracks"
    } else {
        "Queue — upcoming tracks (read-only)"
    };
    frame.render_widget(
        Paragraph::new(title).style(
            Style::default()
                .fg(theme.accent())
                .add_modifier(Modifier::BOLD),
        ),
        layout[0],
    );
    let notice = snapshot.map_or_else(String::new, |s| {
        s.notice.clone().unwrap_or_else(|| {
            format!(
                "{} added {} · {} automatic {} {}. Edits preserve current playback.",
                s.entries.len(),
                if s.entries.len() == 1 {
                    "track"
                } else {
                    "tracks"
                },
                s.context_count,
                if s.context_count == 1 {
                    "track"
                } else {
                    "tracks"
                },
                if s.context_count == 1 {
                    "follows"
                } else {
                    "follow"
                }
            )
        })
    });
    frame.render_widget(
        Paragraph::new(notice)
            .wrap(Wrap { trim: true })
            .style(Style::default().fg(theme.muted())),
        layout[1],
    );
    if let Some(snapshot) = snapshot {
        if snapshot.entries.is_empty() {
            frame.render_widget(
                Paragraph::new(if editable {
                    "No added tracks"
                } else {
                    "Queue is empty"
                })
                .style(Style::default().fg(theme.muted())),
                layout[2],
            );
        } else {
            let items = snapshot.entries.iter().map(|entry| {
                let detail = if entry.detail.is_empty() {
                    String::new()
                } else {
                    format!(" — {}", entry.detail)
                };
                ListItem::new(Line::from(vec![
                    Span::styled(entry.name.clone(), Style::default().fg(theme.foreground())),
                    Span::styled(detail, Style::default().fg(theme.muted())),
                ]))
            });
            let list = List::new(items)
                .highlight_symbol("› ")
                .highlight_style(catalog_highlight_style(theme));
            let mut selection = ListState::default().with_selected(Some(queue.selected));
            frame.render_stateful_widget(list, layout[2], &mut selection);
        }
    }
    let (status, color) = if queue.pending.is_some() {
        ("Loading/updating queue…", theme.warning())
    } else if queue.confirm_clear {
        (
            "Clear added tracks? y confirm · n/Esc cancel",
            theme.warning(),
        )
    } else if let Some(error) = queue.error.as_deref() {
        (error, theme.error())
    } else {
        ("", theme.muted())
    };
    frame.render_widget(
        Paragraph::new(status)
            .wrap(Wrap { trim: true })
            .style(Style::default().fg(color)),
        layout[3],
    );
    let width = layout[4].width;
    let help = if editable {
        Text::from(vec![
            Line::from(fit_hints(
                &[
                    (4, "j/k select"),
                    (3, "d remove"),
                    (2, "J/K move"),
                    (1, "c clear"),
                ],
                HINT_SEPARATOR,
                width,
            )),
            Line::from(fit_hints(
                &[(1, "R refresh"), (2, "Space pause"), (3, "Esc back")],
                HINT_SEPARATOR,
                width,
            )),
        ])
    } else {
        Text::from(fit_hints(
            &[
                (4, "j/k select"),
                (1, "R refresh"),
                (2, "Space pause"),
                (3, "Esc back"),
            ],
            HINT_SEPARATOR,
            width,
        ))
    };
    frame.render_widget(
        Paragraph::new(help)
            .wrap(Wrap { trim: true })
            .style(Style::default().fg(theme.muted())),
        layout[4],
    );
}

fn render_browser(
    frame: &mut Frame,
    area: Rect,
    browser: &crate::browser::BrowserState,
    artwork: &ArtworkState,
    theme: &Theme,
    artwork_renderer: &mut ArtworkRenderer,
) {
    match browser.view() {
        BrowserView::Queue => render_queue(frame, area, browser.queue(), theme),
        BrowserView::Closed | BrowserView::Home => {}
        BrowserView::Editing { query } => render_search_editor(frame, area, query, theme),
        BrowserView::Loading { label } => {
            render_browser_message(
                frame,
                area,
                label,
                theme.warning(),
                &[(2, "Esc back"), (1, "H home"), (3, "q quit")],
                theme,
            );
        }
        BrowserView::Error { message } => {
            render_browser_message(
                frame,
                area,
                message,
                theme.error(),
                &[
                    (3, "Esc back"),
                    (2, "/ new search"),
                    (1, "H home"),
                    (4, "q quit"),
                ],
                theme,
            );
        }
        BrowserView::Page { page, selected } => {
            let layout = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(3),
                    Constraint::Fill(1),
                    Constraint::Length(1),
                ])
                .margin(1)
                .split(area);
            let mut heading = Text::from(vec![
                Line::from(page.title()).style(
                    Style::default()
                        .fg(theme.accent())
                        .add_modifier(Modifier::BOLD),
                ),
                Line::from(page.subtitle()).style(Style::default().fg(theme.muted())),
            ]);
            if let Some(label) = browser.artist_follow_label() {
                heading
                    .lines
                    .push(Line::from(label).style(Style::default().fg(theme.accent())));
            }
            frame.render_widget(Paragraph::new(heading).wrap(Wrap { trim: true }), layout[0]);

            let list_area = catalog_list_area(
                frame,
                layout[1],
                page.artwork_url(*selected).is_some(),
                artwork,
                theme,
                artwork_renderer,
            );

            if page.items().is_empty() {
                frame.render_widget(
                    Paragraph::new("No results")
                        .style(Style::default().fg(theme.muted()))
                        .alignment(Alignment::Center),
                    list_area,
                );
            } else {
                let items = page
                    .items()
                    .iter()
                    .map(|item| catalog_list_item(item, theme));
                let list = List::new(items)
                    .highlight_symbol("› ")
                    .highlight_style(catalog_highlight_style(theme));
                let mut list_state = ListState::default().with_selected(Some(*selected));
                frame.render_stateful_widget(list, list_area, &mut list_state);
            }

            let help = browser.queue_status().map_or_else(
                || {
                    fit_hints(
                        &[
                            (6, "j/k"),
                            (5, "Enter open/play"),
                            (4, "Q add"),
                            (3, "v queue"),
                            (2, "/ search"),
                            (1, "H home"),
                            (7, "Esc back"),
                        ],
                        HINT_SEPARATOR,
                        layout[2].width,
                    )
                },
                str::to_owned,
            );
            frame.render_widget(
                Paragraph::new(help)
                    .style(Style::default().fg(theme.muted()))
                    .alignment(Alignment::Center),
                layout[2],
            );
        }
    }
}

fn catalog_list_area(
    frame: &mut Frame,
    area: Rect,
    has_artwork: bool,
    artwork: &ArtworkState,
    theme: &Theme,
    artwork_renderer: &mut ArtworkRenderer,
) -> Rect {
    const MIN_LIST_WIDTH: u16 = 52;
    const MAX_ARTWORK_HEIGHT: u16 = 22;
    const GAP: u16 = 2;

    if !has_artwork || area.height < 12 || area.width < 88 {
        return area;
    }

    let artwork_height = area
        .height
        .min(MAX_ARTWORK_HEIGHT)
        .min(area.width.saturating_sub(MIN_LIST_WIDTH + GAP) / 2);
    let artwork_width = artwork_height.saturating_mul(2);
    if artwork_width == 0 {
        return area;
    }

    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(artwork_width),
            Constraint::Length(GAP),
            Constraint::Fill(1),
        ])
        .split(area);
    let artwork_area = Rect::new(
        columns[0].x,
        columns[0].y + columns[0].height.saturating_sub(artwork_height) / 2,
        artwork_width,
        artwork_height,
    );
    render_artwork(frame, artwork_area, artwork, theme, artwork_renderer);
    columns[2]
}

fn render_search_editor(frame: &mut Frame, area: Rect, query: &str, theme: &Theme) {
    let centered = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Fill(1),
            Constraint::Length(5),
            Constraint::Fill(1),
        ])
        .margin(1)
        .split(area)[1];
    let input = Paragraph::new(format!("> {query}█"))
        .style(Style::default().fg(theme.foreground()))
        .block(
            Block::new()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.accent()))
                .title(" Search Spotify "),
        );
    frame.render_widget(input, centered);
    let help_area = Rect::new(centered.x, centered.y.saturating_add(3), centered.width, 1);
    frame.render_widget(
        Paragraph::new("Enter search · Esc close")
            .style(Style::default().fg(theme.muted()))
            .alignment(Alignment::Center),
        help_area,
    );
}

fn render_browser_message(
    frame: &mut Frame,
    area: Rect,
    message: &str,
    color: Color,
    hints: &[(u8, &str)],
    theme: &Theme,
) {
    let centered = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Fill(1),
            Constraint::Length(3),
            Constraint::Fill(1),
        ])
        .margin(1)
        .split(area)[1];
    frame.render_widget(
        Paragraph::new(Text::from(vec![
            Line::from(message).style(Style::default().fg(color).add_modifier(Modifier::BOLD)),
            Line::from(fit_hints(hints, HINT_SEPARATOR, centered.width))
                .style(Style::default().fg(theme.muted())),
        ]))
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: true }),
        centered,
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct NowPlayingStage {
    area: Rect,
    artwork_width: u16,
}

fn now_playing_stage(area: Rect) -> NowPlayingStage {
    const MAX_STAGE_WIDTH: u16 = 112;
    const MAX_ARTWORK_HEIGHT: u16 = 24;
    const MIN_METADATA_WIDTH: u16 = 24;
    const COLUMN_GAP: u16 = 2;

    let stage_width = area.width.min(MAX_STAGE_WIDTH);
    let available_artwork_width = stage_width
        .saturating_sub(COLUMN_GAP)
        .saturating_sub(MIN_METADATA_WIDTH);
    let artwork_height = area
        .height
        .min(MAX_ARTWORK_HEIGHT)
        .min(available_artwork_width / 2);
    let artwork_width = artwork_height.saturating_mul(2);

    NowPlayingStage {
        area: Rect::new(
            area.x + area.width.saturating_sub(stage_width) / 2,
            area.y + area.height.saturating_sub(artwork_height) / 2,
            stage_width,
            artwork_height,
        ),
        artwork_width,
    }
}

fn render_metadata(
    frame: &mut Frame,
    area: ratatui::layout::Rect,
    playback: &crate::app::PlaybackState,
    theme: &Theme,
    compact: bool,
) {
    let title = playback.track().title.as_deref().unwrap_or("Unknown track");
    let artists = if playback.track().artists.is_empty() {
        "Unknown artist".to_owned()
    } else {
        playback.track().artists.join(", ")
    };
    let album = playback.track().album.as_deref().unwrap_or("Unknown album");
    let mut metadata = vec![
        Line::from(title).style(
            Style::default()
                .fg(theme.accent())
                .add_modifier(Modifier::BOLD),
        ),
        Line::from(format!("{artists}  [A artist]")).style(Style::default().fg(theme.foreground())),
    ];
    if !compact {
        metadata.push(
            Line::from(format!("{album}  [b album]")).style(Style::default().fg(theme.muted())),
        );
    }
    frame.render_widget(
        Paragraph::new(metadata)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn render_artwork(
    frame: &mut Frame,
    area: ratatui::layout::Rect,
    artwork: &ArtworkState,
    theme: &Theme,
    renderer: &mut ArtworkRenderer,
) {
    match artwork {
        ArtworkState::Ready(_) => renderer.render(frame, area),
        ArtworkState::Loading | ArtworkState::Unavailable | ArtworkState::Failed(_) => {
            let label = match artwork {
                ArtworkState::Loading => "Loading artwork…",
                ArtworkState::Unavailable => "No artwork",
                ArtworkState::Failed(_) => "Artwork unavailable",
                ArtworkState::Ready(_) => unreachable!("handled above"),
            };
            let label_area = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Fill(1),
                    Constraint::Length(1),
                    Constraint::Fill(1),
                ])
                .split(area)[1];
            frame.render_widget(
                Paragraph::new(label)
                    .style(Style::default().fg(theme.muted()))
                    .alignment(Alignment::Center),
                label_area,
            );
        }
    }
}

fn status_color_for_playback(playback: &crate::app::PlaybackState, theme: &Theme) -> Color {
    match playback.status() {
        crate::playback::PlaybackStatus::Playing => theme.accent(),
        crate::playback::PlaybackStatus::Paused
        | crate::playback::PlaybackStatus::Stopped
        | crate::playback::PlaybackStatus::Unknown(_) => theme.muted(),
    }
}

/// The separator between key hints on a hint line.
const HINT_SEPARATOR: &str = " · ";

/// Joins `hints` in order into a line at most `width` display columns wide.
/// Each hint has a priority: while the line is too wide, the hints with the
/// lowest priority are dropped, so every hint shown is whole.
fn fit_hints(hints: &[(u8, &str)], separator: &str, width: u16) -> String {
    let mut priorities = hints
        .iter()
        .map(|(priority, _)| *priority)
        .collect::<Vec<_>>();
    priorities.sort_unstable();
    priorities
        .into_iter()
        .map(|lowest| {
            hints
                .iter()
                .filter(|(priority, _)| *priority >= lowest)
                .map(|(_, hint)| *hint)
                .collect::<Vec<_>>()
                .join(separator)
        })
        .find(|line| Line::raw(line.as_str()).width() <= usize::from(width))
        .unwrap_or_default()
}

fn format_duration(duration: std::time::Duration) -> String {
    let seconds = duration.as_secs();
    if seconds >= 3_600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3_600,
            (seconds % 3_600) / 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

fn status_color(state: &AppState, theme: &Theme) -> Color {
    match state.connection() {
        ConnectionState::Connecting => theme.warning(),
        ConnectionState::Connected => theme.accent(),
        ConnectionState::Disconnected => theme.muted(),
        ConnectionState::Error(_) => theme.error(),
    }
}

fn help_text(state: &AppState) -> &'static str {
    match state.connection() {
        ConnectionState::Connected => "Space play/pause / q quit",
        ConnectionState::Connecting | ConnectionState::Disconnected | ConnectionState::Error(_) => {
            "/ search / a auth / r retry / q quit"
        }
    }
}

fn status_text(state: &AppState) -> String {
    match state.connection() {
        ConnectionState::Connecting => "Connecting to spotifyd…".to_owned(),
        ConnectionState::Disconnected => "spotifyd is disconnected".to_owned(),
        ConnectionState::Error(message) => format!("Playback error: {message}"),
        ConnectionState::Connected => state.playback().map_or_else(
            || "Connected to spotifyd".to_owned(),
            |playback| {
                playback
                    .track()
                    .title
                    .clone()
                    .unwrap_or_else(|| "Unknown track".to_owned())
            },
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use image::DynamicImage;
    use ratatui::{Terminal, backend::TestBackend, style::Color};

    use super::*;
    use crate::{
        app::{AppEvent, ArtworkState},
        artwork::Artwork,
        browser::BrowserCommand,
        catalog::{CatalogEvent, CatalogItemKind, CatalogPage},
        config::{Config, HomeSectionKind},
        home::HomeUpdate,
        playback::{PlaybackSnapshot, PlaybackStatus, TrackMetadata},
    };

    fn rendered_text(terminal: &Terminal<TestBackend>) -> String {
        let buffer = terminal.backend().buffer();
        let area = buffer.area;
        (0..area.height)
            .map(|y| {
                (0..area.width)
                    .filter_map(|x| buffer.cell((x, y)))
                    .map(|cell| cell.symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn queue_management_shows_edit_controls_confirmation_and_read_only_fallback() {
        use crate::queue::{QueueEntry, QueueSnapshot};
        for (width, height) in [(60, 20), (110, 34)] {
            let mut state = AppState::default();
            state.browse(BrowserCommand::OpenQueue);
            state.browser_mut().resolve(CatalogEvent::QueueLoaded {
                request_id: 1,
                result: Ok(QueueSnapshot {
                    revision: "v1".into(),
                    editable: true,
                    context_count: 2,
                    notice: None,
                    entries: vec![QueueEntry {
                        uri: "spotify:track:first".into(),
                        name: "First track".into(),
                        detail: "Artist".into(),
                    }],
                }),
            });
            let text = render_to_text(&state, width, height);
            assert!(text.contains("First track"));
            assert!(!text.contains("1 added tracks"));
            assert!(text.contains("d remove"));
            state.browse(BrowserCommand::ClearQueue);
            assert!(
                render_to_text(&state, width, height).contains("Clear added tracks? y confirm")
            );
            state.browse(BrowserCommand::CancelClearQueue);
            state.browse(BrowserCommand::RefreshQueue);
            state.browser_mut().resolve(CatalogEvent::QueueLoaded {
                request_id: 2,
                result: Ok(QueueSnapshot {
                    revision: String::new(),
                    editable: false,
                    context_count: 0,
                    notice: Some("Upgrade Spotifyd to edit".into()),
                    entries: vec![],
                }),
            });
            let text = render_to_text(&state, width, height);
            assert!(text.contains("read-only"));
            assert!(text.contains("Upgrade Spotifyd"));
            assert!(!text.contains("d remove"));
        }
    }

    #[test]
    fn queue_feedback_is_visible_on_home_and_catalogue_at_multiple_sizes() {
        for home in [true, false] {
            let mut state = AppState::default();
            if home {
                state.browser_mut().apply(BrowserCommand::OpenHome);
            } else {
                state.browser_mut().apply(BrowserCommand::OpenSearch);
                state.browser_mut().apply(BrowserCommand::Insert('x'));
                state.browser_mut().apply(BrowserCommand::Submit);
                state.browser_mut().resolve(CatalogEvent::Loaded {
                    request_id: 1,
                    page: CatalogPage::Search {
                        query: "x".to_owned(),
                        items: vec![],
                    },
                });
            }
            for result in [Ok(2), Err("No active device".to_owned())] {
                state.browser_mut().resolve(CatalogEvent::QueueUpdated {
                    name: "Album".to_owned(),
                    result,
                });
                for (width, height) in [(60, 20), (100, 28), (160, 40)] {
                    let text = render_to_text(&state, width, height);
                    assert!(
                        text.contains(state.browser().queue_status().unwrap()),
                        "missing queue feedback at {width}x{height}: {text}"
                    );
                }
            }
        }
    }

    #[test]
    fn resolved_theme_is_applied_to_the_rendered_cells() {
        let config = Config::from_toml(
            r##"
version = 1
theme = "test"

[themes.test]
border = "#102030"
accent = "#405060"
background = "#010203"
"##,
        )
        .expect("test theme should resolve");
        let backend = TestBackend::new(40, 12);
        let mut terminal = Terminal::new(backend).expect("test backend is infallible");
        let mut artwork_renderer =
            ArtworkRenderer::halfblocks(config.theme()).expect("renderer should start");

        terminal
            .draw(|frame| {
                render(
                    frame,
                    &AppState::default(),
                    config.theme(),
                    &mut artwork_renderer,
                );
            })
            .expect("test backend is infallible");

        let buffer = terminal.backend().buffer();
        let top_left = buffer.cell((0, 0)).expect("cell should exist");
        let title = buffer.cell((2, 0)).expect("cell should exist");
        let body = buffer.cell((1, 1)).expect("cell should exist");
        assert_eq!(top_left.fg, Color::Rgb(0x10, 0x20, 0x30));
        assert_eq!(title.fg, Color::Rgb(0x40, 0x50, 0x60));
        assert_eq!(body.bg, Color::Rgb(0x01, 0x02, 0x03));
    }

    #[test]
    fn configuration_onboarding_explains_every_required_value() {
        let config = Config::default();
        let redirect_uri = "http://127.0.0.1:9876/return";
        let mut state = OnboardingState::edit_client_id(
            std::path::PathBuf::from("/tmp/spotify-tui/config.toml"),
            String::new(),
            redirect_uri.to_owned(),
        );
        for character in "client-id".chars() {
            state.handle_key(crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(character),
                crossterm::event::KeyModifiers::NONE,
            ));
        }
        let mut terminal =
            Terminal::new(TestBackend::new(84, 26)).expect("test backend is infallible");

        terminal
            .draw(|frame| render_onboarding(frame, &state, config.theme()))
            .expect("test backend is infallible");

        let text = rendered_text(&terminal);
        for expected in [
            "SETUP  1 / 2",
            "developer.spotify.com/dashboard",
            redirect_uri,
            "client-id",
            "/tmp/spotify-tui/config.toml",
            "No client secret",
        ] {
            assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
        }
    }

    #[test]
    fn authorization_onboarding_makes_the_local_token_requirement_clear() {
        let config = Config::default();
        let state = OnboardingState::authorize(
            std::path::PathBuf::from("/tmp/spotify-tui/config.toml"),
            "client-id".to_owned(),
            "http://127.0.0.1:8989/callback".to_owned(),
            None,
        );
        let mut terminal =
            Terminal::new(TestBackend::new(84, 26)).expect("test backend is infallible");

        terminal
            .draw(|frame| render_onboarding(frame, &state, config.theme()))
            .expect("test backend is infallible");

        let text = rendered_text(&terminal);
        for expected in [
            "SETUP  2 / 2",
            "Client ID saved",
            "Approve in Spotify",
            "Token saved locally",
            "Open Spotify",
            "e edit client ID",
        ] {
            assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
        }
    }

    #[test]
    fn connection_screen_keeps_phone_free_search_discoverable() {
        let state = AppState::default();
        let theme = Config::default();
        let mut artwork_renderer =
            ArtworkRenderer::halfblocks(theme.theme()).expect("renderer should start");
        let mut terminal =
            Terminal::new(TestBackend::new(60, 12)).expect("test backend is infallible");

        terminal
            .draw(|frame| render(frame, &state, theme.theme(), &mut artwork_renderer))
            .expect("test backend is infallible");

        assert!(rendered_text(&terminal).contains("/ search"));
    }

    #[test]
    fn connected_view_renders_live_metadata_progress_volume_and_controls() {
        let mut state = AppState::default();
        state.reduce(AppEvent::PlaybackUpdated {
            snapshot: PlaybackSnapshot {
                status: PlaybackStatus::Paused,
                track: TrackMetadata {
                    track_id: Some("spotify:track:one".to_owned()),
                    title: Some("Live track".to_owned()),
                    artists: vec!["Artist".to_owned()],
                    album: Some("Album".to_owned()),
                    duration: Some(Duration::from_secs(180)),
                    art_url: None,
                },
                position: Duration::from_secs(12),
                volume: 0.75,
            },
            observed_at: Instant::now(),
        });
        let mut terminal =
            Terminal::new(TestBackend::new(80, 24)).expect("test backend is infallible");
        let theme = Config::default();
        let mut artwork_renderer =
            ArtworkRenderer::halfblocks(theme.theme()).expect("renderer should start");

        terminal
            .draw(|frame| render(frame, &state, theme.theme(), &mut artwork_renderer))
            .expect("test backend is infallible");

        let text = rendered_text(&terminal);
        for expected in [
            "Live track",
            "[A artist]",
            "[b album]",
            "0:12 / 3:00",
            "75%",
            "play/pause",
            "No artwork",
        ] {
            assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
        }
    }

    #[test]
    fn artwork_loading_state_is_visible_in_the_normal_layout() {
        let mut state = AppState::default();
        state.reduce(AppEvent::PlaybackUpdated {
            snapshot: PlaybackSnapshot {
                status: PlaybackStatus::Playing,
                track: TrackMetadata {
                    track_id: Some("spotify:track:one".to_owned()),
                    title: Some("Live track".to_owned()),
                    artists: vec!["Artist".to_owned()],
                    album: Some("Album".to_owned()),
                    duration: Some(Duration::from_secs(180)),
                    art_url: Some("https://example.com/art.jpg".to_owned()),
                },
                position: Duration::ZERO,
                volume: 0.75,
            },
            observed_at: Instant::now(),
        });
        let mut terminal =
            Terminal::new(TestBackend::new(80, 24)).expect("test backend is infallible");
        let theme = Config::default();
        let mut artwork_renderer =
            ArtworkRenderer::halfblocks(theme.theme()).expect("renderer should start");

        terminal
            .draw(|frame| render(frame, &state, theme.theme(), &mut artwork_renderer))
            .expect("test backend is infallible");

        assert!(rendered_text(&terminal).contains("Loading artwork…"));
    }

    #[test]
    fn narrow_layout_prioritizes_playback_over_the_artwork_panel() {
        let mut state = AppState::default();
        state.reduce(AppEvent::PlaybackUpdated {
            snapshot: PlaybackSnapshot {
                status: PlaybackStatus::Paused,
                track: TrackMetadata {
                    track_id: Some("spotify:track:one".to_owned()),
                    title: Some("Live track".to_owned()),
                    artists: vec!["Artist".to_owned()],
                    album: Some("Album".to_owned()),
                    duration: Some(Duration::from_secs(180)),
                    art_url: Some("https://example.com/art.jpg".to_owned()),
                },
                position: Duration::from_secs(12),
                volume: 0.75,
            },
            observed_at: Instant::now(),
        });
        let mut terminal =
            Terminal::new(TestBackend::new(50, 12)).expect("test backend is infallible");
        let theme = Config::default();
        let mut artwork_renderer =
            ArtworkRenderer::halfblocks(theme.theme()).expect("renderer should start");

        terminal
            .draw(|frame| render(frame, &state, theme.theme(), &mut artwork_renderer))
            .expect("test backend is infallible");

        let text = rendered_text(&terminal);
        assert!(text.contains("Live track"));
        assert!(!text.contains("Artwork"));
    }

    #[test]
    fn tall_compact_layout_centers_the_playback_details() {
        let mut state = AppState::default();
        state.reduce(AppEvent::PlaybackUpdated {
            snapshot: PlaybackSnapshot {
                status: PlaybackStatus::Paused,
                track: TrackMetadata {
                    track_id: Some("spotify:track:one".to_owned()),
                    title: Some("Live track".to_owned()),
                    artists: vec!["Artist".to_owned()],
                    album: Some("Album".to_owned()),
                    duration: Some(Duration::from_secs(180)),
                    art_url: Some("https://example.com/art.jpg".to_owned()),
                },
                position: Duration::from_secs(12),
                volume: 0.75,
            },
            observed_at: Instant::now(),
        });
        const TERMINAL_HEIGHT: u16 = 34;
        let mut terminal = Terminal::new(TestBackend::new(58, TERMINAL_HEIGHT))
            .expect("test backend is infallible");
        let theme = Config::default();
        let mut artwork_renderer =
            ArtworkRenderer::halfblocks(theme.theme()).expect("renderer should start");

        terminal
            .draw(|frame| render(frame, &state, theme.theme(), &mut artwork_renderer))
            .expect("test backend is infallible");

        let text = rendered_text(&terminal);
        let lines = text.lines().collect::<Vec<_>>();
        let title_row = lines
            .iter()
            .position(|line| line.contains("Live track"))
            .expect("track title should be visible");
        let progress_row = lines
            .iter()
            .position(|line| line.contains("0:12 / 3:00"))
            .expect("progress should be visible");
        let group_center = (title_row + progress_row) / 2;
        let viewport_center = usize::from(TERMINAL_HEIGHT / 2);

        assert!(
            group_center.abs_diff(viewport_center) <= 2,
            "compact playback group is centered at row {group_center}, expected row {viewport_center}"
        );
    }

    #[test]
    fn tall_layout_keeps_artwork_in_a_bounded_centered_stage() {
        let mut state = AppState::default();
        state.reduce(AppEvent::PlaybackUpdated {
            snapshot: PlaybackSnapshot {
                status: PlaybackStatus::Playing,
                track: TrackMetadata {
                    track_id: Some("spotify:track:one".to_owned()),
                    title: Some("Live track".to_owned()),
                    artists: vec!["Artist".to_owned()],
                    album: Some("Album".to_owned()),
                    duration: Some(Duration::from_secs(180)),
                    art_url: Some("https://example.com/art.jpg".to_owned()),
                },
                position: Duration::ZERO,
                volume: 0.75,
            },
            observed_at: Instant::now(),
        });
        let mut terminal =
            Terminal::new(TestBackend::new(160, 70)).expect("test backend is infallible");
        let theme = Config::default();
        let mut artwork_renderer =
            ArtworkRenderer::halfblocks(theme.theme()).expect("renderer should start");

        terminal
            .draw(|frame| render(frame, &state, theme.theme(), &mut artwork_renderer))
            .expect("test backend is infallible");

        let text = rendered_text(&terminal);
        let lines = text.lines().collect::<Vec<_>>();
        let loading_row = lines
            .iter()
            .position(|line| line.contains("Loading artwork…"))
            .expect("loading state should be visible");
        let viewport_center = 35;

        assert!(
            loading_row.abs_diff(viewport_center) <= 5,
            "artwork placeholder is centered at row {loading_row}, expected near row {viewport_center}"
        );
    }

    #[test]
    fn ready_artwork_does_not_leave_a_rendering_placeholder() {
        let mut state = AppState::default();
        state.reduce(AppEvent::PlaybackUpdated {
            snapshot: PlaybackSnapshot {
                status: PlaybackStatus::Playing,
                track: TrackMetadata {
                    track_id: Some("spotify:track:one".to_owned()),
                    title: Some("Live track".to_owned()),
                    artists: vec!["Artist".to_owned()],
                    album: Some("Album".to_owned()),
                    duration: Some(Duration::from_secs(180)),
                    art_url: Some("https://example.com/art.jpg".to_owned()),
                },
                position: Duration::ZERO,
                volume: 0.75,
            },
            observed_at: Instant::now(),
        });
        state.reduce(AppEvent::ArtworkLoaded {
            track_revision: state.track_revision(),
            artwork: Artwork::new(
                "https://example.com/art.jpg".to_owned(),
                DynamicImage::new_rgb8(8, 8),
            ),
        });
        assert!(matches!(state.artwork(), ArtworkState::Ready(_)));
        let mut terminal =
            Terminal::new(TestBackend::new(100, 30)).expect("test backend is infallible");
        let theme = Config::default();
        let mut artwork_renderer =
            ArtworkRenderer::halfblocks(theme.theme()).expect("renderer should start");

        terminal
            .draw(|frame| render(frame, &state, theme.theme(), &mut artwork_renderer))
            .expect("test backend is infallible");

        assert!(!rendered_text(&terminal).contains("Rendering artwork…"));
    }

    #[test]
    fn artwork_is_rendered_without_a_decorative_frame_or_title() {
        let artwork = ArtworkState::Ready(Artwork::new(
            "https://example.com/art.jpg".to_owned(),
            DynamicImage::new_rgb8(8, 8),
        ));
        let theme = Config::default();
        let mut artwork_renderer =
            ArtworkRenderer::halfblocks(theme.theme()).expect("renderer should start");
        let mut terminal =
            Terminal::new(TestBackend::new(30, 15)).expect("test backend is infallible");

        terminal
            .draw(|frame| {
                render_artwork(
                    frame,
                    Rect::new(2, 2, 20, 10),
                    &artwork,
                    theme.theme(),
                    &mut artwork_renderer,
                );
            })
            .expect("test backend is infallible");

        let buffer = terminal.backend().buffer();
        assert_ne!(
            buffer
                .cell((2, 2))
                .expect("artwork corner should exist")
                .symbol(),
            "┌"
        );
        assert!(!rendered_text(&terminal).contains("Artwork"));
    }

    #[test]
    fn search_editor_replaces_now_playing_and_shows_the_query() {
        let mut state = AppState::default();
        state.browser_mut().apply(BrowserCommand::OpenSearch);
        for character in "enter shikari".chars() {
            state.browser_mut().apply(BrowserCommand::Insert(character));
        }
        let theme = Config::default();
        let mut artwork_renderer =
            ArtworkRenderer::halfblocks(theme.theme()).expect("renderer should start");
        let mut terminal =
            Terminal::new(TestBackend::new(80, 24)).expect("test backend is infallible");

        terminal
            .draw(|frame| render(frame, &state, theme.theme(), &mut artwork_renderer))
            .expect("test backend is infallible");

        let text = rendered_text(&terminal);
        assert!(text.contains("Search Spotify"));
        assert!(text.contains("> enter shikari█"));
        assert!(text.contains("Enter search"));
    }

    #[test]
    fn artist_page_renders_follow_pending_unfollow_and_error_at_common_widths() {
        let mut state = AppState::default();
        state
            .browser_mut()
            .open_current(crate::catalog::TrackDestination::Artist, Some("track"));
        state.browser_mut().resolve(CatalogEvent::Loaded {
            request_id: 1,
            page: CatalogPage::Artist {
                artist: CatalogItem::new(
                    CatalogItemKind::Artist,
                    "artist",
                    "spotify:artist:artist",
                    "Test Artist",
                    "Artist",
                    None,
                ),
                releases: vec![],
                following: false,
            },
        });
        for (width, height) in [(60, 20), (80, 24), (120, 30)] {
            let text = render_to_text(&state, width, height);
            assert!(text.contains("Test Artist"));
            assert!(text.contains("f Follow"));
        }
        state
            .browser_mut()
            .apply(BrowserCommand::ToggleArtistFollow);
        assert!(render_to_text(&state, 80, 24).contains("Updating follow status"));
        state
            .browser_mut()
            .resolve(CatalogEvent::ArtistFollowUpdated {
                id: "artist".to_owned(),
                result: Ok(true),
            });
        assert!(render_to_text(&state, 80, 24).contains("Following · f Unfollow"));
        state
            .browser_mut()
            .apply(BrowserCommand::ToggleArtistFollow);
        state
            .browser_mut()
            .resolve(CatalogEvent::ArtistFollowUpdated {
                id: "artist".to_owned(),
                result: Err("Request failed".to_owned()),
            });
        let text = render_to_text(&state, 80, 24);
        assert!(text.contains("Following · f Unfollow · Request failed"));
    }

    #[test]
    fn catalogue_page_renders_typed_navigable_results() {
        let mut state = AppState::default();
        state.browser_mut().apply(BrowserCommand::OpenSearch);
        state.browser_mut().apply(BrowserCommand::Insert('x'));
        state.browser_mut().apply(BrowserCommand::Submit);
        state.browser_mut().resolve(CatalogEvent::Loaded {
            request_id: 1,
            page: CatalogPage::Search {
                query: "enter shikari".to_owned(),
                items: vec![
                    CatalogItem::new(
                        CatalogItemKind::Artist,
                        "artist",
                        "spotify:artist:artist",
                        "Enter Shikari",
                        "Artist",
                        Some("https://example.com/enter-shikari.jpg".to_owned()),
                    ),
                    CatalogItem::new(
                        CatalogItemKind::Track,
                        "track",
                        "spotify:track:track",
                        "Sorry You're Not a Winner",
                        "Enter Shikari • 3:48",
                        None,
                    ),
                ],
            },
        });
        state.sync_catalog_artwork(Some("https://example.com/enter-shikari.jpg"));
        let theme = Config::default();
        let mut artwork_renderer =
            ArtworkRenderer::halfblocks(theme.theme()).expect("renderer should start");
        let mut terminal =
            Terminal::new(TestBackend::new(100, 28)).expect("test backend is infallible");

        terminal
            .draw(|frame| render(frame, &state, theme.theme(), &mut artwork_renderer))
            .expect("test backend is infallible");

        let text = rendered_text(&terminal);
        for expected in [
            "Search — enter shikari",
            "[Artist]",
            "Enter Shikari",
            "[Track]",
            "Sorry You're Not a Winner",
            "Enter open/play",
            "Loading artwork…",
        ] {
            assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
        }

        let mut narrow_terminal =
            Terminal::new(TestBackend::new(70, 20)).expect("test backend is infallible");
        narrow_terminal
            .draw(|frame| render(frame, &state, theme.theme(), &mut artwork_renderer))
            .expect("test backend is infallible");
        assert!(!rendered_text(&narrow_terminal).contains("Loading artwork…"));
    }

    fn home_item(kind: CatalogItemKind, id: &str, name: &str, detail: &str) -> CatalogItem {
        CatalogItem::new(
            kind,
            id,
            format!("spotify:{}:{id}", kind.to_string().to_ascii_lowercase()),
            name,
            detail,
            None,
        )
    }

    fn home_state() -> AppState {
        let mut state = AppState::default();
        state.browser_mut().set_home_sections(&[
            HomeSectionKind::RecentlyPlayed,
            HomeSectionKind::NewReleases,
            HomeSectionKind::Playlists,
            HomeSectionKind::TopArtists,
        ]);
        state.browser_mut().apply(BrowserCommand::OpenHome);
        state
    }

    fn render_to_text(state: &AppState, width: u16, height: u16) -> String {
        let theme = Config::default();
        let mut artwork_renderer =
            ArtworkRenderer::halfblocks(theme.theme()).expect("renderer should start");
        let mut terminal =
            Terminal::new(TestBackend::new(width, height)).expect("test backend is infallible");
        terminal
            .draw(|frame| render(frame, state, theme.theme(), &mut artwork_renderer))
            .expect("test backend is infallible");
        rendered_text(&terminal)
    }

    #[test]
    fn home_groups_items_under_headings_and_marks_the_selected_item() {
        let mut state = home_state();
        for (kind, item) in [
            (
                HomeSectionKind::RecentlyPlayed,
                home_item(CatalogItemKind::Track, "t", "Solar", "Architects"),
            ),
            (
                HomeSectionKind::NewReleases,
                home_item(
                    CatalogItemKind::Album,
                    "a",
                    "The Sky",
                    "Architects • 2026-10-30",
                ),
            ),
        ] {
            state
                .browser_mut()
                .resolve(CatalogEvent::HomeUpdated(HomeUpdate {
                    kind,
                    items: vec![item],
                    status: HomeSectionStatus::Ready,
                }));
        }
        state.browser_mut().apply(BrowserCommand::Next);

        let text = render_to_text(&state, 100, 28);

        for expected in [
            "Home",
            "Jump back in",
            "[Track]",
            "Solar",
            "New from artists you follow",
            "› [Album]",
            "The Sky — Architects • 2026-10-30",
            "Your playlists · loading…",
            "Connecting to spotifyd…",
            "Esc player",
        ] {
            assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
        }
    }

    #[test]
    fn home_shows_section_failures_and_empty_messages_in_place() {
        let mut state = home_state();
        state
            .browser_mut()
            .resolve(CatalogEvent::HomeUpdated(HomeUpdate {
                kind: HomeSectionKind::RecentlyPlayed,
                items: Vec::new(),
                status: HomeSectionStatus::Notice("quota exceeded".to_owned()),
            }));
        state
            .browser_mut()
            .resolve(CatalogEvent::HomeUpdated(HomeUpdate {
                kind: HomeSectionKind::NewReleases,
                items: Vec::new(),
                status: HomeSectionStatus::Ready,
            }));

        let text = render_to_text(&state, 100, 28);

        assert!(text.contains("quota exceeded"), "{text}");
        assert!(
            text.contains("No recent releases from artists you follow"),
            "{text}"
        );
    }

    #[test]
    fn home_keeps_the_current_track_in_view() {
        let mut state = home_state();
        state.reduce(AppEvent::PlaybackUpdated {
            snapshot: PlaybackSnapshot {
                track: TrackMetadata {
                    track_id: Some("track".to_owned()),
                    title: Some("Solar".to_owned()),
                    artists: vec!["Architects".to_owned()],
                    album: None,
                    art_url: None,
                    duration: None,
                },
                status: PlaybackStatus::Playing,
                position: Duration::ZERO,
                volume: 0.5,
            },
            observed_at: Instant::now(),
        });

        let text = render_to_text(&state, 100, 28);

        assert!(text.contains("PLAYING · Solar — Architects"), "{text}");
    }

    #[test]
    fn home_fits_a_small_terminal_without_panicking() {
        let text = render_to_text(&home_state(), 40, 12);

        assert!(text.contains("Home"), "{text}");
    }

    /// The rendered row that contains `marker`, without borders or padding.
    fn row_with<'a>(text: &'a str, marker: &str) -> &'a str {
        text.lines()
            .find(|line| line.contains(marker))
            .map_or("", |line| {
                line.trim_matches(|character: char| character == '│' || character.is_whitespace())
            })
    }

    fn playing_state() -> AppState {
        let mut state = AppState::default();
        state.reduce(AppEvent::PlaybackUpdated {
            snapshot: PlaybackSnapshot {
                status: PlaybackStatus::Playing,
                track: TrackMetadata {
                    track_id: Some("spotify:track:one".to_owned()),
                    title: Some("Live track".to_owned()),
                    artists: vec!["Artist".to_owned()],
                    album: Some("Album".to_owned()),
                    duration: Some(Duration::from_secs(180)),
                    art_url: None,
                },
                position: Duration::from_secs(12),
                volume: 0.5,
            },
            observed_at: Instant::now(),
        });
        state
    }

    #[test]
    fn player_key_hints_fit_the_hint_line_at_every_width() {
        let state = playing_state();
        for (width, height, expected) in [
            (
                80,
                24,
                "v queue · / search · A artist · b album · Space play/pause · q quit",
            ),
            (44, 16, "v queue · / search · A artist · q quit"),
            (60, 20, "v queue · / search · A artist · b album · q quit"),
            (
                86,
                24,
                "v queue · / search · A artist · b album · Space play/pause · p/n track · q quit",
            ),
            (
                100,
                30,
                "v queue · / search · H home · A artist · b album · Space play/pause · p/n track · q quit",
            ),
        ] {
            let text = render_to_text(&state, width, height);
            assert_eq!(
                row_with(&text, "v queue"),
                expected,
                "player hints at {width}x{height}:\n{text}"
            );
        }
    }

    #[test]
    fn browser_and_onboarding_key_hints_stay_whole_in_a_small_terminal() {
        use crate::queue::{QueueEntry, QueueSnapshot};

        let mut home = home_state();
        home.reduce(AppEvent::PlaybackDisconnected);
        let mut page = AppState::default();
        page.browser_mut().apply(BrowserCommand::OpenSearch);
        page.browser_mut().apply(BrowserCommand::Insert('x'));
        page.browser_mut().apply(BrowserCommand::Submit);
        page.browser_mut().resolve(CatalogEvent::Loaded {
            request_id: 1,
            page: CatalogPage::Search {
                query: "x".to_owned(),
                items: vec![],
            },
        });
        let mut error = AppState::default();
        error.browser_mut().apply(BrowserCommand::OpenSearch);
        error.browser_mut().apply(BrowserCommand::Insert('x'));
        error.browser_mut().apply(BrowserCommand::Submit);
        error.browser_mut().resolve(CatalogEvent::Failed {
            request_id: 1,
            message: "Search failed".to_owned(),
        });
        let mut queue = AppState::default();
        queue.browse(BrowserCommand::OpenQueue);
        queue.browser_mut().resolve(CatalogEvent::QueueLoaded {
            request_id: 1,
            result: Ok(QueueSnapshot {
                revision: "v1".into(),
                editable: true,
                context_count: 0,
                notice: None,
                entries: vec![QueueEntry {
                    uri: "spotify:track:first".into(),
                    name: "First track".into(),
                    detail: "Artist".into(),
                }],
            }),
        });

        for (state, marker, expected) in [
            (&home, "Esc player", "j/k · Enter open/play · Esc player"),
            (
                &page,
                "Esc back",
                "j/k · Enter open/play · Q add · Esc back",
            ),
            (&error, "Esc back", "Esc back · / new search · q quit"),
            (&queue, "j/k select", "j/k select · d remove · J/K move"),
            (&queue, "Esc back", "R refresh · Space pause · Esc back"),
        ] {
            let text = render_to_text(state, 44, 16);
            assert_eq!(row_with(&text, marker), expected, "at 44x16:\n{text}");
        }

        let config = Config::default();
        let path = std::path::PathBuf::from("/tmp/spotify-tui/config.toml");
        let redirect_uri = "http://127.0.0.1:8989/callback".to_owned();
        for (state, width, height, marker, expected) in [
            (
                OnboardingState::authorize(
                    path.clone(),
                    "client-id".to_owned(),
                    redirect_uri.clone(),
                    None,
                ),
                44,
                16,
                "Enter open Spotify",
                "Enter open Spotify · q quit",
            ),
            (
                OnboardingState::edit_client_id(path, String::new(), redirect_uri),
                54,
                20,
                "Enter save",
                "Enter save & continue  ·  Esc quit",
            ),
        ] {
            let mut terminal =
                Terminal::new(TestBackend::new(width, height)).expect("test backend is infallible");
            terminal
                .draw(|frame| render_onboarding(frame, &state, config.theme()))
                .expect("test backend is infallible");
            let text = rendered_text(&terminal);
            assert_eq!(
                row_with(&text, marker),
                expected,
                "onboarding at {width}x{height}:\n{text}"
            );
        }
    }
    #[test]
    fn key_hints_drop_the_lowest_priority_first_and_keep_their_order() {
        let hints = [(2, "a b"), (1, "c d"), (3, "e f")];
        // "·" is two bytes but one column, so the full line is 15 columns.
        assert_eq!(fit_hints(&hints, HINT_SEPARATOR, 15), "a b · c d · e f");
        assert_eq!(fit_hints(&hints, HINT_SEPARATOR, 14), "a b · e f");
        assert_eq!(fit_hints(&hints, HINT_SEPARATOR, 8), "e f");
        assert_eq!(fit_hints(&hints, HINT_SEPARATOR, 2), "");
    }
}
