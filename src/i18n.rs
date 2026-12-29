use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Ru,
}

impl Lang {
    /// Detect Windows user UI language: Russian / Belarusian -> Ru, everything else -> En.
    pub fn detect_system() -> Self {
        let lang_id = unsafe { GetUserDefaultUILanguage() };
        let primary = lang_id & 0x03FF;
        // 0x19 = Russian, 0x23 = Belarusian
        if primary == 0x19 || primary == 0x23 {
            Lang::Ru
        } else {
            Lang::En
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "EN",
            Lang::Ru => "RU",
        }
    }

    pub fn cli_code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ru => "ru",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Lang::En => Lang::Ru,
            Lang::Ru => Lang::En,
        }
    }

    pub fn drives_heading(self) -> &'static str {
        match self {
            Lang::En => "DRIVES",
            Lang::Ru => "ДИСКИ",
        }
    }

    pub fn combined(self) -> &'static str {
        match self {
            Lang::En => "All Drives",
            Lang::Ru => "Суммарно",
        }
    }

    pub fn combined_tooltip(self) -> &'static str {
        match self {
            Lang::En => "Combined sunburst chart across all fixed local drives",
            Lang::Ru => "Объединённая диаграмма по всем локальным дискам",
        }
    }

    pub fn ring_depth(self) -> &'static str {
        match self {
            Lang::En => "Ring depth",
            Lang::Ru => "Глубина колец",
        }
    }

    pub fn folder_btn(self) -> &'static str {
        match self {
            Lang::En => "Folder...",
            Lang::Ru => "Папка...",
        }
    }

    pub fn folder_btn_tip(self) -> &'static str {
        match self {
            Lang::En => "Pick any custom folder to scan",
            Lang::Ru => "Выбрать произвольную папку для сканирования",
        }
    }

    pub fn theme_toggle_tip(self) -> &'static str {
        match self {
            Lang::En => "Switch Light / Dark theme",
            Lang::Ru => "Переключить светлую / тёмную тему",
        }
    }

    pub fn lang_toggle_tip(self) -> &'static str {
        match self {
            Lang::En => "Switch language (EN / RU)",
            Lang::Ru => "Переключить язык (RU / EN)",
        }
    }

    pub fn mft_active_tip(self) -> &'static str {
        match self {
            Lang::En => "Direct NTFS $MFT reader is active (running as Administrator)",
            Lang::Ru => "Активно прямое чтение NTFS $MFT с правами администратора",
        }
    }

    pub fn mft_elevate_label(self) -> &'static str {
        match self {
            Lang::En => "MFT · Admin",
            Lang::Ru => "MFT · Админ",
        }
    }

    pub fn mft_elevate_tip(self) -> &'static str {
        match self {
            Lang::En => "Relaunch as Administrator for instant NTFS $MFT scanning",
            Lang::Ru => "Перезапустить от имени администратора для мгновенного сканирования NTFS $MFT",
        }
    }

    pub fn method_label(self, method: crate::scanner::ScanMethod) -> &'static str {
        use crate::scanner::ScanMethod;
        match (self, method) {
            (_, ScanMethod::NtfsMft) => "NTFS MFT",
            (Lang::En, ScanMethod::ParallelWalk) => "Multi-threaded",
            (Lang::Ru, ScanMethod::ParallelWalk) => "Многопоточный",
            (Lang::En, ScanMethod::Combined) => "Combined",
            (Lang::Ru, ScanMethod::Combined) => "Суммарно",
        }
    }

    pub fn scanning_prefix(self) -> &'static str {
        match self {
            Lang::En => "Scanning",
            Lang::Ru => "Сканирование",
        }
    }

    pub fn select_drive_prompt(self) -> &'static str {
        match self {
            Lang::En => "Select a drive or folder",
            Lang::Ru => "Выберите диск или папку",
        }
    }

    pub fn empty_canvas_prompt(self) -> &'static str {
        match self {
            Lang::En => "Select a drive on the left or click \"Folder...\"",
            Lang::Ru => "Выберите диск слева или нажмите «Папка...»",
        }
    }

    pub fn waiting_data(self) -> &'static str {
        match self {
            Lang::En => "Waiting for data...",
            Lang::Ru => "Ожидание данных...",
        }
    }

    pub fn free_space(self) -> &'static str {
        match self {
            Lang::En => "Free space",
            Lang::Ru => "Свободное место",
        }
    }

    pub fn free_space_available(self) -> &'static str {
        match self {
            Lang::En => "Available on drive",
            Lang::Ru => "Доступно на диске",
        }
    }

    pub fn free_space_short(self) -> &'static str {
        match self {
            Lang::En => "Free",
            Lang::Ru => "Свободно",
        }
    }

    pub fn file_kind(self) -> &'static str {
        match self {
            Lang::En => "File",
            Lang::Ru => "Файл",
        }
    }

    pub fn ready(self) -> &'static str {
        match self {
            Lang::En => "Ready",
            Lang::Ru => "Готово",
        }
    }

    pub fn cancel(self) -> &'static str {
        match self {
            Lang::En => "Cancel",
            Lang::Ru => "Отмена",
        }
    }

    pub fn status_hint(self) -> &'static str {
        match self {
            Lang::En => "Explorer (Right-click) · Click — drill in · Center — up",
            Lang::Ru => "Проводник (ПКМ) · Клик — внутрь · Центр — назад",
        }
    }

    pub fn dock_free_on(self) -> &'static str {
        match self {
            Lang::En => "Include free space (on)",
            Lang::Ru => "Учитывать свободное место (вкл.)",
        }
    }

    pub fn dock_free_off(self) -> &'static str {
        match self {
            Lang::En => "Fill 360° without free space",
            Lang::Ru => "Заполнить 360° без свободного места",
        }
    }

    pub fn dock_up(self) -> &'static str {
        match self {
            Lang::En => "Up one level (Alt+↑)",
            Lang::Ru => "На уровень выше (Alt+↑)",
        }
    }

    pub fn dock_back(self) -> &'static str {
        match self {
            Lang::En => "Back (Backspace)",
            Lang::Ru => "Назад (Backspace)",
        }
    }

    pub fn dock_rescan(self) -> &'static str {
        match self {
            Lang::En => "Rescan (F5)",
            Lang::Ru => "Пересканировать (F5)",
        }
    }

    pub fn dock_delete_enabled(self) -> &'static str {
        match self {
            Lang::En => "Move current folder to Recycle Bin",
            Lang::Ru => "Удалить текущую папку в Корзину",
        }
    }

    pub fn dock_delete_disabled(self) -> &'static str {
        match self {
            Lang::En => "Open a subfolder or right-click a wedge to delete",
            Lang::Ru => "Зайдите в папку или нажмите ПКМ по сектору для удаления",
        }
    }

    pub fn menu_open_inside(self) -> &'static str {
        match self {
            Lang::En => "Drill into folder",
            Lang::Ru => "Перейти внутрь",
        }
    }

    pub fn menu_open_explorer(self) -> &'static str {
        match self {
            Lang::En => "Open in Explorer",
            Lang::Ru => "Открыть в Проводнике",
        }
    }

    pub fn menu_open_terminal(self) -> &'static str {
        match self {
            Lang::En => "Open terminal here",
            Lang::Ru => "Открыть терминал здесь",
        }
    }

    pub fn menu_copy_path(self) -> &'static str {
        match self {
            Lang::En => "Copy path",
            Lang::Ru => "Копировать путь",
        }
    }

    pub fn menu_rescan_folder(self) -> &'static str {
        match self {
            Lang::En => "Rescan folder",
            Lang::Ru => "Пересканировать папку",
        }
    }

    pub fn menu_delete_bin(self) -> &'static str {
        match self {
            Lang::En => "Move to Recycle Bin",
            Lang::Ru => "Удалить в Корзину",
        }
    }

    pub fn toast_copied(self) -> &'static str {
        match self {
            Lang::En => "Path copied to clipboard",
            Lang::Ru => "Путь скопирован в буфер обмена",
        }
    }

    pub fn toast_deleted_prefix(self) -> &'static str {
        match self {
            Lang::En => "Moved to Recycle Bin:",
            Lang::Ru => "Перемещено в Корзину:",
        }
    }

    pub fn confirm_delete_title(self, is_dir: bool) -> &'static str {
        match (self, is_dir) {
            (Lang::En, true) => "Move folder to Recycle Bin?",
            (Lang::En, false) => "Move file to Recycle Bin?",
            (Lang::Ru, true) => "Переместить папку в Корзину?",
            (Lang::Ru, false) => "Переместить файл в Корзину?",
        }
    }
}
