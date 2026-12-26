mod data;

use data::{Month, Report};
use silka::prelude::*;

fn main() -> silka::Result {
    window().run(dashboard)
}

fn window() -> silka::App {
    app(env!("CARGO_PKG_NAME"))
        .size(1000.0, 720.0)
        .min_size(760.0, 520.0)
        .merged_title_bar()
        .theme_file(concat!(env!("CARGO_MANIFEST_DIR"), "/theme.silka"))
}

fn dashboard(cx: &BuildCtx) -> View {
    // Runs on a background thread, once; the window stays responsive meanwhile.
    let report = use_resource(|_cancel| data::load());

    let (status, body) = match report.get() {
        Load::Loading => ("Loading".to_string(), message("Loading the report")),
        Load::Failed(error) => ("Failed".to_string(), message(error)),
        Load::Ready(report) => (format!("{} months", report.months.len()), overview(&report)),
    };
    scaffold(cx, env!("CARGO_PKG_NAME"))
        .action(appearance_button(cx))
        .status(status)
        .body(body)
        .into()
}

fn message(line: impl Into<String>) -> View {
    div()
        .p_8()
        .items_center()
        .child(text(line.into()).text_color(ColorToken::SecondaryLabel))
        .into()
}

fn overview(report: &Report) -> View {
    let months = report.months.clone();
    div()
        .p_6()
        .gap_4()
        .child(
            div()
                .flex()
                .gap_4()
                .child(expanded(figure("Income", report.income())))
                .child(expanded(figure("Spending", report.spending())))
                .child(expanded(figure(
                    "Balance",
                    report.income() - report.spending(),
                ))),
        )
        .child(
            line_chart(months.clone())
                .category()
                .x_label(|m: &Month| m.name.to_string())
                .y_named("Income", |m: &Month| m.income)
                .y_named("Spending", |m: &Month| m.spending)
                .legend(true),
        )
        .child(expanded(component("months", move |_cx| {
            months_table(months.clone())
        })))
        .into()
}

fn figure(name: &str, amount: f64) -> View {
    card_padded([
        View::from(text(name).text_sm().text_color(ColorToken::SecondaryLabel)),
        View::from(
            text(money(amount))
                .font(FontToken::Title2)
                .text_color(ColorToken::Label),
        ),
    ])
    .into()
}

fn months_table(months: Vec<Month>) -> View {
    let state = use_table_state();
    let columns = vec![
        col("Month").flex(1.0),
        col("Income").flex(1.0).trailing(),
        col("Spending").flex(1.0).trailing(),
    ];
    let count = months.len();
    table(state, columns, count, move |row, column| {
        let m = &months[row];
        text(match column {
            0 => m.name.to_string(),
            1 => money(m.income),
            _ => money(m.spending),
        })
        .text_color(ColorToken::Label)
        .single_line()
        .into()
    })
    .label("Months")
    .into()
}

fn money(amount: f64) -> String {
    format!("${amount:.0}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_replaces_the_loading_message() {
        let mut ui = window().test(dashboard).size(1000.0, 720.0);
        assert!(ui.has_label("Loading the report"));

        // The work runs on another thread; wait for it, then draw its result.
        ui.ui().tasks().wait_for_idle();
        ui.settle();
        assert!(ui.has_label("$27400"), "{}", ui.access_dump());
        assert!(ui.has_label("6 months"));
    }
}
