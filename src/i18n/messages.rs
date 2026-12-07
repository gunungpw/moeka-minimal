use super::{UiLanguage, command_label_index};

macro_rules! messages {
    ($($key:ident => $values:expr),+ $(,)?) => {
        #[derive(Clone, Copy, Debug)]
        pub(crate) enum MessageKey { $($key),+ }
        impl MessageKey {
            #[cfg(test)]
            const ALL: &'static [Self] = &[$(Self::$key),+];

            pub(crate) fn text(self, language: UiLanguage) -> &'static str {
                let values: [&str; 12] = match self { $(Self::$key => $values),+ };
                values[command_label_index(language)]
            }
        }
    };
}

messages! {
    EmptyDocumentHint => [
        "Type / for commands or right-click to insert formatting…", "键入 / 命令或右键插入格式…", "輸入 / 指令或按右鍵插入格式…",
        "/ でコマンド、右クリックで書式を挿入…", "/ 명령 또는 오른쪽 클릭으로 서식 삽입…",
        "Tapez / pour les commandes ou faites un clic droit pour insérer un format…",
        "/ für Befehle eingeben oder per Rechtsklick formatieren…", "Escriba / para comandos o haga clic derecho para insertar formato…",
        "Digite / para comandos ou clique com o botão direito para inserir formatação…", "Введите / для команд или нажмите правую кнопку для форматирования…",
        "اكتب / للأوامر أو انقر بالزر الأيمن لإدراج التنسيق…", "कमांड के लिए / लिखें या फ़ॉर्मेट जोड़ने के लिए दायाँ क्लिक करें…"
    ],
    PlainText => ["Plain Text", "纯文本", "純文字", "プレーンテキスト", "일반 텍스트", "Texte brut", "Nur Text", "Texto sin formato", "Texto simples", "Простой текст", "نص عادي", "सादा पाठ"],
    Binary => ["Binary", "二进制", "二進位", "バイナリ", "바이너리", "Binaire", "Binär", "Binario", "Binário", "Двоичный файл", "ملف ثنائي", "बाइनरी"],
    ChooseImage => ["Choose Image", "选择图片", "選擇圖片", "画像を選択", "이미지 선택", "Choisir une image", "Bild auswählen", "Elegir imagen", "Escolher imagem", "Выбрать изображение", "اختيار صورة", "छवि चुनें"],
    AnchorMissing => ["Heading or anchor not found: {anchor}", "未找到标题或锚点：{anchor}", "找不到標題或錨點：{anchor}", "見出しまたはアンカーが見つかりません: {anchor}", "제목 또는 앵커를 찾을 수 없음: {anchor}", "Titre ou ancre introuvable : {anchor}", "Überschrift oder Anker nicht gefunden: {anchor}", "No se encontró el título o ancla: {anchor}", "Título ou âncora não encontrado: {anchor}", "Заголовок или якорь не найден: {anchor}", "لم يُعثر على العنوان أو الرابط الداخلي: {anchor}", "शीर्षक या एंकर नहीं मिला: {anchor}"],
    CopyImageFailed => ["Could not copy image", "无法复制图片", "無法複製圖片", "画像をコピーできません", "이미지를 복사할 수 없음", "Impossible de copier l'image", "Bild konnte nicht kopiert werden", "No se pudo copiar la imagen", "Não foi possível copiar a imagem", "Не удалось скопировать изображение", "تعذر نسخ الصورة", "छवि कॉपी नहीं हो सकी"],
    UnknownCommand => ["Unknown command", "未知命令", "未知指令", "不明なコマンド", "알 수 없는 명령", "Commande inconnue", "Unbekannter Befehl", "Comando desconocido", "Comando desconhecido", "Неизвестная команда", "أمر غير معروف", "अज्ञात कमांड"],
    ProfileStarted => ["Runtime profile started", "已开始运行时性能分析", "已開始執行時效能分析", "実行時プロファイルを開始しました", "런타임 프로파일링 시작됨", "Profilage d'exécution démarré", "Laufzeitprofilierung gestartet", "Perfil de ejecución iniciado", "Perfil de execução iniciado", "Профилирование запущено", "بدأ تحليل أداء التشغيل", "रनटाइम प्रोफ़ाइल शुरू हुई"],
    ProfileStopped => ["Runtime profile stopped", "已停止运行时性能分析", "已停止執行時效能分析", "実行時プロファイルを停止しました", "런타임 프로파일링 중지됨", "Profilage d'exécution arrêté", "Laufzeitprofilierung beendet", "Perfil de ejecución detenido", "Perfil de execução parado", "Профилирование остановлено", "توقف تحليل أداء التشغيل", "रनटाइम प्रोफ़ाइल बंद हुई"],
    ProfileStartFailed => ["Failed to start runtime profile", "无法开始运行时性能分析", "無法開始執行時效能分析", "実行時プロファイルを開始できません", "런타임 프로파일링을 시작할 수 없음", "Échec du démarrage du profilage", "Laufzeitprofilierung konnte nicht gestartet werden", "No se pudo iniciar el perfil de ejecución", "Falha ao iniciar perfil de execução", "Не удалось запустить профилирование", "تعذر بدء تحليل الأداء", "रनटाइम प्रोफ़ाइल शुरू नहीं हो सकी"],
    ProfileStopFailed => ["Failed to stop runtime profile", "无法停止运行时性能分析", "無法停止執行時效能分析", "実行時プロファイルを停止できません", "런타임 프로파일링을 중지할 수 없음", "Échec de l'arrêt du profilage", "Laufzeitprofilierung konnte nicht beendet werden", "No se pudo detener el perfil de ejecución", "Falha ao parar perfil de execução", "Не удалось остановить профилирование", "تعذر إيقاف تحليل الأداء", "रनटाइम प्रोफ़ाइल बंद नहीं हो सकी"],
    ProfileNotRunning => ["Runtime profile is not running", "尚未开始运行时性能分析", "尚未開始執行時效能分析", "実行時プロファイルは動作していません", "런타임 프로파일링이 실행 중이 아님", "Le profilage n'est pas en cours", "Laufzeitprofilierung läuft nicht", "El perfil de ejecución no está activo", "O perfil de execução não está ativo", "Профилирование не запущено", "تحليل الأداء غير قيد التشغيل", "रनटाइम प्रोफ़ाइल नहीं चल रही"],
    ProfileSnapshotWritten => ["Diagnostic snapshot saved", "已保存诊断快照", "已儲存診斷快照", "診断スナップショットを保存しました", "진단 스냅샷 저장됨", "Instantané de diagnostic enregistré", "Diagnoseschnappschuss gespeichert", "Instantánea de diagnóstico guardada", "Instantâneo de diagnóstico salvo", "Диагностический снимок сохранён", "حُفظت اللقطة التشخيصية", "निदान स्नैपशॉट सहेजा गया"],
    ProfileSnapshotFailed => ["Failed to save diagnostic snapshot", "无法保存诊断快照", "無法儲存診斷快照", "診断スナップショットを保存できません", "진단 스냅샷을 저장할 수 없음", "Échec de l'enregistrement du diagnostic", "Diagnoseschnappschuss konnte nicht gespeichert werden", "No se pudo guardar la instantánea", "Falha ao salvar instantâneo", "Не удалось сохранить диагностический снимок", "تعذر حفظ اللقطة التشخيصية", "निदान स्नैपशॉट सहेजा नहीं जा सका"],
    ProfileOutput => ["Profile output directory", "性能分析输出目录", "效能分析輸出目錄", "プロファイル出力先", "프로파일 출력 폴더", "Dossier de sortie du profilage", "Profil-Ausgabeordner", "Carpeta de salida del perfil", "Pasta de saída do perfil", "Папка результатов профилирования", "مجلد نتائج التحليل", "प्रोफ़ाइल आउटपुट फ़ोल्डर"],
    ProfileInstructions => ["Press {stop} to stop, or {snapshot} to save a snapshot.", "按 {stop} 停止分析，或按 {snapshot} 保存快照。", "按 {stop} 停止分析，或按 {snapshot} 儲存快照。", "{stop} で停止、{snapshot} でスナップショットを保存します。", "{stop}로 중지하거나 {snapshot}로 스냅샷을 저장하세요.", "Appuyez sur {stop} pour arrêter, ou {snapshot} pour enregistrer un instantané.", "Mit {stop} stoppen oder mit {snapshot} einen Schnappschuss speichern.", "Pulse {stop} para detener o {snapshot} para guardar una instantánea.", "Pressione {stop} para parar ou {snapshot} para salvar um instantâneo.", "Нажмите {stop} для остановки или {snapshot} для сохранения снимка.", "اضغط {stop} للإيقاف أو {snapshot} لحفظ لقطة.", "रोकने के लिए {stop} या स्नैपशॉट सहेजने के लिए {snapshot} दबाएँ।"],
    ProfileStartInstruction => ["Press {shortcut} to start profiling before taking a snapshot.", "请先按 {shortcut} 开始分析，再保存快照。", "請先按 {shortcut} 開始分析，再儲存快照。", "スナップショットを作成する前に {shortcut} で開始してください。", "스냅샷을 만들기 전에 {shortcut}로 프로파일링을 시작하세요.", "Appuyez sur {shortcut} pour lancer le profilage avant de créer un instantané.", "Vor dem Schnappschuss die Profilierung mit {shortcut} starten.", "Pulse {shortcut} para iniciar el perfil antes de tomar una instantánea.", "Pressione {shortcut} para iniciar o perfil antes de criar um instantâneo.", "Перед созданием снимка запустите профилирование нажатием {shortcut}.", "اضغط {shortcut} لبدء التحليل قبل أخذ لقطة.", "स्नैपशॉट लेने से पहले {shortcut} से प्रोफ़ाइल शुरू करें।"],
    ProfileTimeline => ["JSON timeline", "JSON 时间线", "JSON 時間軸", "JSON タイムライン", "JSON 타임라인", "Chronologie JSON", "JSON-Zeitleiste", "Cronología JSON", "Linha do tempo JSON", "Временная шкала JSON", "الخط الزمني JSON", "JSON समयरेखा"],
    ProfileStacks => ["CPU folded stacks", "CPU 折叠调用栈", "CPU 摺疊呼叫堆疊", "CPU 折りたたみスタック", "CPU 접힌 스택", "Piles CPU repliées", "Gefaltete CPU-Stacks", "Pilas CPU plegadas", "Pilhas CPU recolhidas", "Свёрнутые стеки CPU", "مكدسات CPU المطوية", "CPU समेटे गए स्टैक"],
    TableColumn => ["Column", "列", "欄", "列", "열", "Colonne", "Spalte", "Columna", "Coluna", "Столбец", "عمود", "स्तंभ"],
    TableCell => ["Cell", "单元格", "儲存格", "セル", "셀", "Cellule", "Zelle", "Celda", "Célula", "Ячейка", "خلية", "सेल"],
    DailyNoteFailed => ["Could not create the daily note", "无法创建今日日记", "無法建立今日日記", "今日のデイリーノートを作成できません", "오늘의 데일리 노트를 만들 수 없습니다", "Impossible de créer la note quotidienne", "Tägliche Notiz konnte nicht erstellt werden", "No se pudo crear la nota diaria", "Não foi possível criar a nota diária", "Не удалось создать ежедневную заметку", "تعذر إنشاء ملاحظة اليوم", "आज का दैनिक नोट नहीं बनाया जा सका"]
}

impl MessageKey {
    pub(crate) fn format(self, language: UiLanguage, arguments: &[(&str, &str)]) -> String {
        let mut template = self.text(language);
        let mut result = String::new();
        while let Some((before, after)) = template.split_once('{') {
            result.push_str(before);
            let (key, rest) = after.split_once('}').expect("valid localized placeholder");
            let value = arguments
                .iter()
                .find(|(name, _)| *name == key)
                .expect("localized message argument is present")
                .1;
            result.push_str(value);
            template = rest;
        }
        result.push_str(template);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholders(text: &str) -> Vec<&str> {
        let mut keys = text
            .split('{')
            .skip(1)
            .map(|part| part.split_once('}').unwrap().0)
            .collect::<Vec<_>>();
        keys.sort();
        keys
    }

    #[test]
    fn ui_messages_cover_all_languages_with_identical_placeholders() {
        for key in MessageKey::ALL {
            let english = key.text(UiLanguage::English);
            for &language in UiLanguage::supported() {
                let text = key.text(language);
                assert!(!text.is_empty(), "{key:?} {language:?}");
                assert_eq!(
                    placeholders(text),
                    placeholders(english),
                    "{key:?} {language:?}"
                );
                if language != UiLanguage::English {
                    assert_ne!(text, english, "{key:?} untranslated for {language:?}");
                }
            }
        }
        let anchor = "{snapshot}<x>";
        assert!(
            MessageKey::AnchorMissing
                .format(UiLanguage::ChineseSimplified, &[("anchor", anchor)])
                .ends_with(anchor)
        );
    }
}
