//! Возврат ранее установленных бета-сборок на последний стабильный выпуск.

use super::App;
use crate::{downloads::Status as Download, ipc::ToUi, update::Version};

impl App {
    /// Бета-сборки больше не поддерживаются: автоматически возвращаем их на стабильный выпуск.
    /// На Windows обновление скачивается и устанавливается автоматически; на Linux
    /// показывается штатная команда пакетного установщика.
    pub(super) fn check_beta_rollback(&mut self) {
        if !Version::current().is_beta() {
            return;
        }
        if self.downloads.iter().any(|d| d.status == Download::Active) {
            return;
        }
        if (self.updater.rollback_due() || !self.updater.rolling_back())
            && self.updater.rollback(&self.events)
        {
            self.send(&ToUi::Toast {
                text: "Бета-канал отключён: возвращаю стабильную версию Axiom",
            });
            self.push_update(false);
        }
    }
}
