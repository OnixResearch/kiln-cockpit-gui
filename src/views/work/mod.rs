//! Work queue, PR approvals, work inspector, and live Slurm cluster monitor view.

mod approvals;
mod cluster;
mod inspector;
mod queue;

impl crate::shell::CockpitApp {
    pub(crate) fn view_work(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let mode_bar = queue::subview::mode_bar(self, p, self.snapshot.work.len());
        if self.work_sub_view == crate::core::WorkQueueSubView::LiveSlurm {
            return iced::widget::column![mode_bar, cluster::render_panel(self, p)]
                .spacing(12)
                .width(iced::Length::Fill)
                .into();
        }
        iced::widget::column![
            mode_bar,
            queue::subview::merge_train_banner(self, p),
            approvals::render_panel(self, p),
            queue::render_panel(self, p),
        ]
        .spacing(12)
        .into()
    }
}
