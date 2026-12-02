//! Slurm batch job submission form.

struct FieldSpec<'a> {
    label: &'static str,
    placeholder: &'a str,
    value: &'a str,
    width: f32,
    on_input: fn(String) -> crate::shell::Message,
}

fn labeled_input<'a>(
    p: crate::theme::KilnPalette,
    spec: FieldSpec<'a>,
) -> iced::Element<'a, crate::shell::Message> {
    let width = iced::Length::Fixed(spec.width);
    iced::widget::column![
        iced::widget::text(spec.label)
            .font(crate::views::FONT_MONO_BOLD)
            .size(9)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None),
        iced::widget::text_input(spec.placeholder, spec.value)
            .style(crate::theme::input_style(p))
            .on_input(spec.on_input)
            .padding([5, 8])
            .size(11)
            .width(width),
    ]
    .spacing(3)
    .width(width)
    .into()
}

fn field_row<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    default_part: &'a str,
) -> iced::Element<'a, crate::shell::Message> {
    let f = &app.slurm_submit_form;
    let specs = [
        FieldSpec {
            label: "PARTITION",
            placeholder: default_part,
            value: &f.partition,
            width: 104.0,
            on_input: crate::shell::Message::SlurmPartitionChanged,
        },
        FieldSpec {
            label: "CPUS",
            placeholder: "4",
            value: &f.cpus,
            width: 64.0,
            on_input: crate::shell::Message::SlurmCpusChanged,
        },
        FieldSpec {
            label: "MEM (MB)",
            placeholder: "8192",
            value: &f.mem_mb,
            width: 86.0,
            on_input: crate::shell::Message::SlurmMemChanged,
        },
        FieldSpec {
            label: "GPUS",
            placeholder: "0",
            value: &f.gpus,
            width: 60.0,
            on_input: crate::shell::Message::SlurmGpusChanged,
        },
        FieldSpec {
            label: "TIME (MIN)",
            placeholder: "60",
            value: &f.time_min,
            width: 78.0,
            on_input: crate::shell::Message::SlurmTimeChanged,
        },
    ];
    let fields: Vec<iced::Element<'a, crate::shell::Message>> = specs
        .into_iter()
        .map(|spec| labeled_input(p, spec))
        .collect();
    crate::views::wrap_row(fields)
        .spacing(8.0)
        .line_spacing(6.0)
        .into()
}

fn command_row(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let f = &app.slurm_submit_form;
    let is_submit_ready = app.prove_slurm_submit_form().is_ok();
    let cmd_input = iced::widget::text_input("Batch command (e.g. hostname && date)", &f.command)
        .style(crate::theme::input_style(p))
        .on_input(crate::shell::Message::SlurmCommandChanged)
        .padding([6, 10])
        .size(11)
        .width(iced::Length::Fill);
    let cmd_input = if is_submit_ready {
        cmd_input.on_submit(crate::shell::Message::SubmitSlurmJobForm)
    } else {
        cmd_input
    };
    iced::widget::row![
        cmd_input,
        iced::widget::button(
            iced::widget::text("SUBMIT JOB")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([6, 12])
        .on_press_maybe(is_submit_ready.then_some(crate::shell::Message::SubmitSlurmJobForm)),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill)
    .into()
}

pub(super) fn render_form<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    default_part: &'a str,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::column![field_row(app, p, default_part), command_row(app, p)].spacing(8),
    )
    .padding([10, 12])
    .width(iced::Length::Fill)
    .style(crate::theme::table_head_style(p))
    .into()
}
