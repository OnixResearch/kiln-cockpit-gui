//! Interactive Cairn & Lattice Visual Editor view powered by `rat-nodegraph`
//! and `iced::widget::canvas`.
//!
//! Renders a NASA-1975 industrial blueprint canvas with background grid,
//! smooth Bezier typed edges with directional arrowheads, styled node cards
//! with kind badges and typed port sockets, live wiring preview, drag-to-move,
//! drag-to-pan, zoom controls, Sugiyama auto-layout, and a right-hand
//! Inspector + Diagnostics + Live Export panel.

mod bar;
mod graph;
mod palette;
mod side;

pub use graph::style::{DEFAULT_FIT_HEIGHT, DEFAULT_FIT_WIDTH, contrasting_ink};

impl crate::shell::CockpitApp {
    pub(crate) fn view_editor(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let ed = &self.graph_editor;
        let diags = ed.validate();
        let summary = side::checks::summarize_diagnostics(&diags);

        let toolbar_panel =
            bar::build_controls_panel(self, p, summary.err_count, summary.warn_count);

        let canvas_widget = crate::views::clipped_canvas(graph::surface::CanvasProgram {
            state: ed,
            palette: p,
            node_severity: summary.node_severity,
        })
        .width(iced::Length::Fill)
        .height(iced::Length::Fill);

        let canvas_panel = iced::widget::container(canvas_widget)
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .clip(true)
            .style(crate::theme::framed_panel_style(p));

        let inspector = side::build_inspector_panel(self, p, &diags);
        let right_panel = iced::widget::container(inspector)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p));

        let workspace = crate::views::adaptive_split(canvas_panel, right_panel)
            .min_row_width(640.0)
            .spacing(12.0)
            .ratio(crate::views::AdaptiveSplitRatio::FixedSecondary(312.0))
            .row_height(560.0)
            .stacked_heights(360.0, None);

        iced::widget::column![toolbar_panel, workspace]
            .spacing(10)
            .width(iced::Length::Fill)
            .into()
    }
}
