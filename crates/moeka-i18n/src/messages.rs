use super::{UiLanguage, command_label_index};

macro_rules! messages {
    ($($key:ident => $values:expr),+ $(,)?) => {
        #[derive(Clone, Copy, Debug)]
        pub enum MessageKey { $($key),+ }
        impl MessageKey {
            #[cfg(test)]
            const ALL: &'static [Self] = &[$(Self::$key),+];

            pub fn text(self, language: UiLanguage) -> &'static str {
                let values: [&str; 6] = match self { $(Self::$key => $values),+ };
                values[command_label_index(language)]
            }
        }
    };
}

messages! {
    EmptyDocumentHint => ["Type / for commands or right-click to insert formatting…", "键入 / 命令或右键插入格式…", "輸入 / 指令或按右鍵插入格式…", "/ でコマンド、右クリックで書式を挿入…", "/ 명령 또는 오른쪽 클릭으로 서식 삽입…", "اكتب / للأوامر أو انقر بالزر الأيمن لإدراج التنسيق…"],
    ChooseImage => ["Choose Image", "选择图片", "選擇圖片", "画像を選択", "이미지 선택", "اختيار صورة"],
    AnchorMissing => ["Heading or anchor not found: {anchor}", "未找到标题或锚点：{anchor}", "找不到標題或錨點：{anchor}", "見出しまたはアンカーが見つかりません: {anchor}", "제목 또는 앵커를 찾을 수 없음: {anchor}", "لم يُعثر على العنوان أو الرابط الداخلي: {anchor}"],
    UnknownCommand => ["Unknown command", "未知命令", "未知指令", "不明なコマンド", "알 수 없는 명령", "أمر غير معروف"],
    ProfileStarted => ["Runtime profile started", "已开始运行时性能分析", "已開始執行時效能分析", "実行時プロファイルを開始しました", "런타임 프로파일링 시작됨", "بدأ تحليل أداء التشغيل"],
    ProfileStopped => ["Runtime profile stopped", "已停止运行时性能分析", "已停止執行時效能分析", "実行時プロファイルを停止しました", "런타임 프로파일링 중지됨", "توقف تحليل أداء التشغيل"],
    ProfileStartFailed => ["Failed to start runtime profile", "无法开始运行时性能分析", "無法開始執行時效能分析", "実行時プロファイルを開始できません", "런타임 프로파일링을 시작할 수 없음", "تعذر بدء تحليل الأداء"],
    ProfileStopFailed => ["Failed to stop runtime profile", "无法停止运行时性能分析", "無法停止執行時效能分析", "実行時プロファイルを停止できません", "런타임 프로파일링을 중지할 수 없음", "تعذر إيقاف تحليل الأداء"],
    ProfileNotRunning => ["Runtime profile is not running", "尚未开始运行时性能分析", "尚未開始執行時效能分析", "実行時プロファイルは動作していません", "런타임 프로파일링이 실행 중이 아님", "تحليل الأداء غير قيد التشغيل"],
    ProfileSnapshotWritten => ["Diagnostic snapshot saved", "已保存诊断快照", "已儲存診斷快照", "診断スナップショットを保存しました", "진단 스냅샷 저장됨", "حُفظت اللقطة التشخيصية"],
    ProfileSnapshotFailed => ["Failed to save diagnostic snapshot", "无法保存诊断快照", "無法儲存診斷快照", "診断スナップショットを保存できません", "진단 스냅샷을 저장할 수 없음", "تعذر حفظ اللقطة التشخيصية"],
    ProfileOutput => ["Profile output directory", "性能分析输出目录", "效能分析輸出目錄", "プロファイル出力先", "프로파일 출력 폴더", "مجلد نتائج التحليل"],
    ProfileInstructions => ["Press {stop} to stop, or {snapshot} to save a snapshot.", "按 {stop} 停止分析，或按 {snapshot} 保存快照。", "按 {stop} 停止分析，或按 {snapshot} 儲存快照。", "{stop} で停止、{snapshot} でスナップショットを保存します。", "{stop}로 중지하거나 {snapshot}로 스냅샷을 저장하세요.", "اضغط {stop} للإيقاف أو {snapshot} لحفظ لقطة."],
    ProfileStartInstruction => ["Press {shortcut} to start profiling before taking a snapshot.", "请先按 {shortcut} 开始分析，再保存快照。", "請先按 {shortcut} 開始分析，再儲存快照。", "スナップショットを作成する前に {shortcut} で開始してください。", "스냅샷을 만들기 전에 {shortcut}로 프로파일링을 시작하세요.", "اضغط {shortcut} لبدء التحليل قبل أخذ لقطة."],
    ProfileTimeline => ["JSON timeline", "JSON 时间线", "JSON 時間軸", "JSON タイムライン", "JSON 타임라인", "الخط الزمني JSON"],
    ProfileStacks => ["CPU folded stacks", "CPU 折叠调用栈", "CPU 摺疊呼叫堆疊", "CPU 折りたたみスタック", "CPU 접힌 스택", "مكدسات CPU المطوية"],
    TableColumn => ["Column", "列", "欄", "列", "열", "عمود"],
    TableCell => ["Cell", "单元格", "儲存格", "セル", "셀", "خلية"],
    DailyNoteFailed => ["Could not create the daily note", "无法创建今日日记", "無法建立今日日記", "今日のデイリーノートを作成できません", "오늘의 데일리 노트를 만들 수 없습니다", "تعذر إنشاء ملاحظة اليوم"]
}

impl MessageKey {
    pub fn format(self, language: UiLanguage, arguments: &[(&str, &str)]) -> String {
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
