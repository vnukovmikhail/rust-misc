#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([320.0, 240.0]),
        ..Default::default()
    };
    eframe::run_native(
        "My egui App",
        options,
        Box::new(|_cc| Ok(Box::<MyApp>::default())),
    )
}

struct MyApp {
    text: String,
    count: usize,
}

impl Default for MyApp {
    fn default() -> Self {
        Self {
            text: String::new(),
            count: 1,
        }
    }
}

impl eframe::App for MyApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("My egui Application");
            ui.horizontal(|ui| {
                let name_label = ui.label("Null?");
                ui.text_edit_singleline(&mut self.text)
                    .labelled_by(name_label.id);
            });
            ui.add(egui::Slider::new(&mut self.count, 0..=100).text("count"));
            if ui.button("Increment").clicked() {
                self.count += 1;
            }
            ui.label(format!("Hi '{}'?, count {}!", self.text, self.count));
        });
    }
}
