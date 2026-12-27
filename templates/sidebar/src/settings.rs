use silka::prelude::*;

const APPEARANCES: [(&str, Option<Appearance>); 3] = [
    ("System", None),
    ("Light", Some(Appearance::Light)),
    ("Dark", Some(Appearance::Dark)),
];

pub fn page(cx: &BuildCtx) -> View {
    let theme = ThemeControl::of(cx);
    let chosen = theme.choice().appearance;

    let appearance = segmented_control(APPEARANCES.map(|(label, _)| segment(label)))
        .label("Appearance")
        .selected(APPEARANCES.iter().position(|a| a.1 == chosen).unwrap_or(0))
        .on_select(move |i| theme.set_appearance(APPEARANCES[i].1));

    let preset = segmented_control([segment("Cupertino"), segment("Tailwind")])
        .label("Style")
        .selected(usize::from(theme.theme().preset == Preset::Tailwind))
        .on_select(move |i| theme.set_preset(Preset::ALL[i]));

    div()
        .p_6()
        .child(form([
            field("Appearance", appearance),
            field("Style", preset),
        ]))
        .into()
}
