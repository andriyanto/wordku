//! About › Dukungan (Help › Dukungan): how to support WordKu's development. WordKu is free; a
//! contribution is voluntary and goes to its developer by the e-wallets he named. The text is
//! the owner's, in Indonesian (the wallets are Indonesian ones); it is his to change.

use egui::{RichText, Ui};


/// The e-wallets that take a contribution, and the number of each.
pub const WALLETS: [(&str, &str); 2] = [("GoPay", "085110534589"), ("DANA", "085110534589")];
/// The name the wallets are in.
pub const ACCOUNT_NAME: &str = "Andri Yanto";

/// The page: what a contribution is for, the wallets with a button that copies each number, and
/// the name they are in.
pub(crate) fn support_ui(ui: &mut Ui) {
    ui.label(RichText::new(tl!("Dukung pengembangan WordKu")).font(crate::theme::semibold(18.0)));
    ui.add_space(4.0);
    ui.label(tl!("WordKu gratis digunakan. Jika bermanfaat, Anda dapat mendukung pengembangnya secara sukarela."));
    ui.add_space(8.0);
    // The wallets' names are shown as they are in every language, but go through the catalog
    // like all interface text.
    let labels = [tl!("GoPay:"), tl!("DANA:")];
    for ((wallet, number), label) in WALLETS.into_iter().zip(labels) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).strong());
            ui.label(RichText::new(number).monospace());
            let copy = ui.button(tl!("Salin")).on_hover_text(crate::i18n::fmt(tl!("Salin nomor {wallet}"), &[("wallet", wallet)]));
            copy.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{} {wallet}", tl!("Salin"))));
            if copy.clicked() {
                ui.ctx().copy_text(number.to_string());
            }
        });
    }
    ui.add_space(4.0);
    ui.label(crate::i18n::fmt(tl!("a.n. {name}"), &[("name", ACCOUNT_NAME)]));
    ui.add_space(8.0);
    ui.label(RichText::new(tl!("Terima kasih atas dukungan Anda.")).weak());
}

#[cfg(test)]
mod tests {
    use egui_kittest::kittest::Queryable;

    /// The page says what the owner asked it to say, and Salin puts a wallet's number on the
    /// clipboard.
    #[test]
    fn the_page_names_the_wallets_and_copies_a_number() {
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(600.0, 300.0))
            .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
            .build_ui(super::support_ui);
        h.run_steps(2);
        for text in [
            "Dukung pengembangan WordKu",
            "WordKu gratis digunakan. Jika bermanfaat, Anda dapat mendukung pengembangnya secara sukarela.",
            "GoPay:",
            "DANA:",
            "a.n. Andri Yanto",
        ] {
            assert!(h.query_by_label(text).is_some(), "{text}");
        }
        assert_eq!(h.query_all_by_label("085110534589").count(), 2);
        h.get_by_label("Salin DANA").click();
        let mut copied = false;
        for _ in 0..3 {
            h.step();
            copied |= h.output().platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(t) if t == "085110534589"));
        }
        assert!(copied, "the number is copied");
    }

    /// Help › Dukungan and `ui.dialog {"name": "support"}` open About on its Dukungan tab, the
    /// fifth; the tab is there beside the others.
    #[test]
    fn help_support_opens_the_about_dialog_on_its_tab() {
        let mut a = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
        a.run("ui.dialog", serde_json::json!({"name": "support"})).unwrap();
        assert!(matches!(a.dialog, Some(crate::dialogs::Dialog::About { tab: 4 })), "{:?}", a.dialog.as_ref().map(crate::dialogs::Dialog::name));
        a.ui.language = "en".into();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 800.0)).build_ui_state(
            |ui, app: &mut crate::WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        h.run_steps(4);
        assert!(h.query_by_label("Dukung pengembangan WordKu").is_some(), "the page shows");
        assert!(h.query_all_by_label("Dukungan").next().is_some(), "the tab is there");
        assert!(h.query_by_label("Contributors").is_some(), "beside the other tabs");
    }
}
