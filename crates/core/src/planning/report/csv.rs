use std::path::Path;

use super::WeeklyReport;

impl WeeklyReport {
    /// Export daily minutes and weekly allowances. The report omits event
    /// titles and notes and includes every category, just like the chart.
    ///
    /// # Errors
    /// Returns an error if the destination exists or the write fails.
    pub fn export_csv(&self, path: &Path) -> Result<(), String> {
        let mut text = String::from("Category");
        for date in self.dates {
            text.push(',');
            text.push_str(&date.to_string());
        }
        text.push_str(",Total minutes,Budget minutes,Remaining minutes\r\n");
        for category in &self.categories {
            push_name(&mut text, category.category.name());
            push_times(&mut text, &category.daily_minutes, category.minutes());
            text.push(',');
            if let Some(budget) = category.budget_minutes {
                text.push_str(&budget.to_string());
            }
            text.push(',');
            if let Some(remaining) = category.remaining_minutes() {
                text.push_str(&remaining.to_string());
            }
            text.push_str("\r\n");
        }
        text.push_str("Week total");
        push_times(&mut text, &self.daily_minutes, self.minutes());
        text.push_str(",,\r\n");
        crate::planning::write_new_export(path, text.as_bytes())
    }
}

fn push_times(text: &mut String, days: &[u32; 7], total: u32) {
    for minutes in days.iter().copied().chain([total]) {
        text.push(',');
        text.push_str(&minutes.to_string());
    }
}

fn push_name(text: &mut String, name: &str) {
    text.push('"');
    // Quoting alone does not stop spreadsheet programs interpreting a formula.
    if name.trim_start().starts_with(['=', '+', '-', '@']) {
        text.push('\'');
    }
    text.push_str(&name.replace('"', "\"\""));
    text.push('"');
}
