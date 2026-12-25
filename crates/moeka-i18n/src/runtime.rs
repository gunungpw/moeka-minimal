//! First-party runtime messages keep their identity until formatted. External
//! OS/library errors and document-controlled values are appended unchanged.
use super::{UiLanguage, command_label_index};
use std::fmt;
#[cfg(not(test))]
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(not(test))]
static LANGUAGE: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
thread_local! {
    // Independent GPUI apps in parallel tests must not change each other's locale.
    static LANGUAGE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn set_language(language: UiLanguage) {
    #[cfg(not(test))]
    LANGUAGE.store(command_label_index(language), Ordering::Relaxed);
    #[cfg(test)]
    LANGUAGE.set(command_label_index(language));
}

pub fn language() -> UiLanguage {
    #[cfg(not(test))]
    let index = LANGUAGE.load(Ordering::Relaxed);
    #[cfg(test)]
    let index = LANGUAGE.get();
    UiLanguage::supported()[index]
}

/// Operation identifiers remain stable for admission/rate limiting; only their
/// presentation is localized. Unknown internal operations use the generic label.
pub fn operation_text(operation: &str) -> RuntimeText {
    match operation {
        "save" | "save as" | "save and close" | "auto-save" | "save undo history" => {
            RuntimeText::WriteFile
        }
        "Save settings" => RuntimeText::SaveSettings,
        "copy"
        | "copy selected image"
        | "import clipboard resources"
        | "import dropped attachments" => RuntimeText::CopyFile,
        "rename" | "move" => RuntimeText::MoveFile,
        "delete" => RuntimeText::DeleteFile,
        "create folder" => RuntimeText::CreateDirectory,
        "create file" => RuntimeText::WriteFile,
        "prepare clipboard export" => RuntimeText::PrepareExport,
        "write export" => RuntimeText::SaveExport,
        "publish clipboard export" | "copy image to clipboard" => RuntimeText::ClipboardFailed,
        "load document image" | "Read file list thumbnail" => RuntimeText::ImageRead,
        "read document"
        | "read export source"
        | "read file information"
        | "Read file list preview"
        | "Read file list previews"
        | "Refresh file list previews" => RuntimeText::ReadFile,
        "Open launch path" | "Open preview tab" | "Open tab" | "Restore tab" => {
            RuntimeText::OpenFile
        }
        "Read sidebar directory"
        | "Read file list directory"
        | "Expand sidebar directories"
        | "Count directory documents" => RuntimeText::ReadDirectory,
        "Search workspace"
        | "Find files"
        | "Continue search"
        | "search wiki links"
        | "search recent wiki links"
        | "Filter sidebar files" => RuntimeText::SearchFiles,
        "resolve Markdown link"
        | "resolve wiki link target"
        | "Check file"
        | "reveal referenced file" => RuntimeText::InspectPath,
        _ => RuntimeText::FileAction,
    }
}

macro_rules! catalog {
    ($($key:ident => $values:expr),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[allow(dead_code)] // Some messages are used only by other platform backends.
        pub enum RuntimeText { $($key),+ }
        impl RuntimeText {
            #[cfg(test)]
            const ALL: &'static [Self] = &[$(Self::$key),+];
            pub fn text(self, language: UiLanguage) -> &'static str {
                let values: [&str; 6] = match self { $(Self::$key => $values),+ };
                values[command_label_index(language)]
            }
        }
    };
}

catalog! {
    TransferConflict => ["The transfer destination already exists; it was not overwritten", "传输目标已存在，未覆盖原内容", "傳輸目標已存在，未覆寫原內容", "転送先は既に存在するため上書きしませんでした", "전송 대상이 이미 있어 덮어쓰지 않았습니다", "وجهة النقل موجودة بالفعل؛ لم تتم الكتابة فوقها"],
    TransferChanged => ["The source or destination changed during transfer", "传输期间源或目标发生了变化", "傳輸期間來源或目標發生變更", "転送中に転送元または転送先が変更されました", "전송 중 원본 또는 대상이 변경되었습니다", "تغير المصدر أو الوجهة أثناء النقل"],
    TransferUncertain => ["The transfer outcome is uncertain; verify both locations before retrying", "传输结果不确定，请核实源和目标后再重试", "傳輸結果不確定，請確認來源與目標後再重試", "転送結果が不明です。再試行する前に両方の場所を確認してください", "전송 결과가 불확실합니다. 다시 시도하기 전에 양쪽 위치를 확인하세요", "نتيجة النقل غير مؤكدة؛ تحقق من الموقعين قبل إعادة المحاولة"],
    TransferCleanupFailed => ["Could not clean up the transfer session", "无法清理传输会话", "無法清理傳輸工作階段", "転送セッションをクリーンアップできませんでした", "전송 세션을 정리하지 못했습니다", "تعذر تنظيف جلسة النقل"],
    TransferCopyRetained => ["Any created destination is retained. The write outcome may be uncertain; verify before retrying", "已创建的目标将保留。写入结果可能不确定，请核实后再重试", "已建立的目標將保留。寫入結果可能不確定，請確認後再重試", "作成済みの転送先は保持されます。書き込み結果が不明な場合があるため再試行前に確認してください", "생성된 대상은 유지됩니다. 쓰기 결과가 불확실할 수 있으니 다시 시도하기 전에 확인하세요", "يتم الاحتفاظ بأي وجهة تم إنشاؤها. قد تكون نتيجة الكتابة غير مؤكدة؛ تحقق قبل إعادة المحاولة"],
    TransferMoveRetained => ["Any created destination is retained. Source removal or rename may be uncertain; verify before retrying", "已创建的目标将保留。源的删除或重命名结果可能不确定，请核实后再重试", "已建立的目標將保留。來源刪除或重新命名的結果可能不確定，請確認後再重試", "作成済みの転送先は保持されます。転送元の削除や名前変更の結果が不明な場合があるため再試行前に確認してください", "생성된 대상은 유지됩니다. 원본 삭제 또는 이름 변경 결과가 불확실할 수 있으니 다시 시도하기 전에 확인하세요", "يتم الاحتفاظ بأي وجهة تم إنشاؤها. قد يكون حذف المصدر أو إعادة تسميته غير مؤكد؛ تحقق قبل إعادة المحاولة"],
    DocumentUnavailable => ["Document contents are not available", "文档内容不可用", "文件內容無法使用", "文書の内容を利用できません", "문서 내용을 사용할 수 없습니다", "محتوى المستند غير متاح"],
    RecoveryUnavailable => ["This tab has no recoverable contents", "此标签页没有可恢复的内容", "此分頁沒有可還原的內容", "このタブには復元できる内容がありません", "이 탭에는 복구할 수 있는 내용이 없습니다", "لا تحتوي علامة التبويب على محتوى قابل للاستعادة"],
    ExportBusy => ["Another export is still running; wait for it to finish", "另一个导出任务仍在进行中，请等待完成", "另一個匯出工作仍在進行中，請等待完成", "別のエクスポートが実行中です。完了までお待ちください", "다른 내보내기가 진행 중입니다. 완료될 때까지 기다리세요", "هناك عملية تصدير أخرى قيد التشغيل؛ انتظر اكتمالها"],
    FeatureUnavailable => ["This feature is unavailable in this build", "当前构建不支持此功能", "目前組建不支援此功能", "このビルドではこの機能を利用できません", "이 빌드에서는 이 기능을 사용할 수 없습니다", "هذه الميزة غير متاحة في هذا الإصدار"],
    RenderFailed => ["Could not render the document", "无法渲染文档", "無法呈現文件", "文書を描画できません", "문서를 렌더링할 수 없습니다", "تعذر عرض المستند"],
    ResourceLoadFailed => ["Could not load export images or fonts", "无法加载导出所需的图片或字体", "無法載入匯出所需的圖片或字型", "エクスポート用の画像またはフォントを読み込めません", "내보낼 이미지 또는 글꼴을 불러올 수 없습니다", "تعذر تحميل صور التصدير أو خطوطه"],
    InvalidDimensions => ["Invalid image or document dimensions", "图片或文档尺寸无效", "圖片或文件尺寸無效", "画像または文書のサイズが無効です", "이미지 또는 문서 크기가 잘못되었습니다", "أبعاد الصورة أو المستند غير صالحة"],
    NativeRendererFailed => ["Could not initialize the native renderer", "无法初始化系统渲染器", "無法初始化系統呈現器", "ネイティブレンダラーを初期化できません", "네이티브 렌더러를 초기화할 수 없습니다", "تعذر تهيئة العارض الأصلي"],
    WebKitRequired => ["PDF/PNG export requires WebKitGTK; install libwebkit2gtk-4.1-0 or webkit2gtk4.1", "导出 PDF/PNG 需要 WebKitGTK，请安装 libwebkit2gtk-4.1-0 或 webkit2gtk4.1", "匯出 PDF/PNG 需要 WebKitGTK，請安裝 libwebkit2gtk-4.1-0 或 webkit2gtk4.1", "PDF/PNG エクスポートには WebKitGTK が必要です。libwebkit2gtk-4.1-0 または webkit2gtk4.1 をインストールしてください", "PDF/PNG 내보내기에는 WebKitGTK가 필요합니다. libwebkit2gtk-4.1-0 또는 webkit2gtk4.1을 설치하세요", "يتطلب PDF/PNG ‏WebKitGTK؛ ثبّت libwebkit2gtk-4.1-0 أو webkit2gtk4.1"],
    DesktopRequired => ["Export requires an available Wayland/X11 desktop", "导出需要可用的 Wayland/X11 桌面", "匯出需要可用的 Wayland/X11 桌面", "エクスポートには使用可能な Wayland/X11 デスクトップが必要です", "내보내기에는 사용 가능한 Wayland/X11 데스크톱이 필요합니다", "يتطلب التصدير سطح مكتب Wayland/X11 متاحًا"],
    InvalidOutput => ["The renderer returned empty or invalid output", "渲染器返回了空白或无效结果", "呈現器傳回空白或無效結果", "レンダラーが空または無効な結果を返しました", "렌더러가 비어 있거나 잘못된 결과를 반환했습니다", "أعاد العارض نتيجة فارغة أو غير صالحة"],
    MeasureFailed => ["Could not measure the complete document layout", "无法测量完整文档布局", "無法測量完整文件配置", "文書全体のレイアウトを測定できません", "전체 문서 레이아웃을 측정할 수 없습니다", "تعذر قياس تخطيط المستند بالكامل"],
    InvalidRequest => ["Invalid application request", "应用请求无效", "應用程式請求無效", "アプリケーションの要求が無効です", "잘못된 애플리케이션 요청", "طلب تطبيق غير صالح"],
    TempDirectory => ["Could not create temporary export files", "无法创建临时导出文件", "無法建立暫存匯出檔案", "一時エクスポートファイルを作成できません", "임시 내보내기 파일을 만들 수 없습니다", "تعذر إنشاء ملفات تصدير مؤقتة"],
    ImageRead => ["Could not read the image", "无法读取图片", "無法讀取圖片", "画像を読み取れません", "이미지를 읽을 수 없습니다", "تعذرت قراءة الصورة"],
    ImageDecode => ["Could not decode the image", "无法解码图片", "無法解碼圖片", "画像をデコードできません", "이미지를 디코딩할 수 없습니다", "تعذر فك ترميز الصورة"],
    ImageTooLarge => ["Image exceeds the size or memory limit", "图片超出大小或内存限制", "圖片超出大小或記憶體限制", "画像がサイズまたはメモリの上限を超えています", "이미지가 크기 또는 메모리 제한을 초과했습니다", "تتجاوز الصورة حد الحجم أو الذاكرة"],
    ImagesTooLarge => ["Export images exceed the document size limit", "导出图片总量超出文档大小限制", "匯出圖片總量超出文件大小限制", "エクスポート画像が文書のサイズ制限を超えています", "내보낼 이미지가 문서 크기 제한을 초과했습니다", "تتجاوز صور التصدير حد حجم المستند"],
    RemoteImageNotDownloaded => ["Remote images are not downloaded", "远程图片不会被下载", "遠端圖片不會被下載", "リモート画像はダウンロードされません", "원격 이미지는 다운로드되지 않습니다", "لا يتم تنزيل الصور البعيدة"],
    FileMissing => ["File or link target was not found", "未找到文件或链接目标", "找不到檔案或連結目標", "ファイルまたはリンク先が見つかりません", "파일 또는 링크 대상을 찾을 수 없습니다", "لم يُعثر على الملف أو هدف الرابط"],
    WorkspaceRootProtected => ["Remove the workspace before renaming, moving or deleting its root folder", "请先移除工作区，再重命名、移动或删除其根目录", "請先移除工作區，再重新命名、移動或刪除其根目錄", "ルートフォルダーを変更する前にワークスペースを削除してください", "루트 폴더를 변경하기 전에 작업 영역을 제거하세요", "أزل مساحة العمل قبل تغيير المجلد الجذر"],
    InvalidPath => ["Invalid file path or file URL", "文件路径或文件 URL 无效", "檔案路徑或檔案 URL 無效", "ファイルパスまたはファイル URL が無効です", "파일 경로 또는 파일 URL이 잘못되었습니다", "مسار الملف أو عنوانه غير صالح"],
    HomeUnavailable => ["Home directory is unavailable", "用户目录不可用", "使用者目錄無法使用", "ホームディレクトリを利用できません", "홈 디렉터리를 사용할 수 없습니다", "المجلد الرئيسي غير متاح"],
    ReadFile => ["Read file", "读取文件", "讀取檔案", "ファイルを読み込む", "파일 읽기", "قراءة الملف"],
    WriteFile => ["Write file", "写入文件", "寫入檔案", "ファイルを書き込む", "파일 쓰기", "كتابة الملف"],
    InspectPath => ["Inspect path", "检查路径", "檢查路徑", "パスを調べる", "경로 검사", "فحص المسار"],
    ReadDirectory => ["Read directory", "读取目录", "讀取目錄", "ディレクトリを読み込む", "디렉터리 읽기", "قراءة المجلد"],
    CreateDirectory => ["Create directory", "创建目录", "建立目錄", "ディレクトリを作成する", "디렉터리 만들기", "إنشاء مجلد"],
    CopyFile => ["Copy file", "复制文件", "複製檔案", "ファイルをコピーする", "파일 복사", "نسخ الملف"],
    MoveFile => ["Move or rename file", "移动或重命名文件", "移動或重新命名檔案", "ファイルの移動または名前変更", "파일 이동 또는 이름 변경", "نقل الملف أو إعادة تسميته"],
    DeleteFile => ["Delete file", "删除文件", "刪除檔案", "ファイルを削除する", "파일 삭제", "حذف الملف"],
    SaveSettings => ["Save settings", "保存设置", "儲存設定", "設定を保存する", "설정 저장", "حفظ الإعدادات"],
    SearchFiles => ["Search workspace files", "搜索工作区文件", "搜尋工作區檔案", "ワークスペースのファイルを検索", "작업 공간 파일 검색", "البحث في ملفات مساحة العمل"],
    OpenFile => ["Open file", "打开文件", "開啟檔案", "ファイルを開く", "파일 열기", "فتح الملف"],
    FileAction => ["File operation", "文件操作", "檔案操作", "ファイル操作", "파일 작업", "عملية ملف"],
    TaskBusy => ["A previous operation is still running; no duplicate was started", "上一个操作仍在运行，未启动重复任务", "上一個操作仍在執行，未啟動重複工作", "前の操作が実行中のため重複した処理は開始されませんでした", "이전 작업이 실행 중이며 중복 작업은 시작되지 않았습니다", "العملية السابقة مستمرة؛ لم تبدأ عملية مكررة"],
    TaskNotStarted => ["The filesystem task could not start; try again later", "文件系统任务未能启动，请稍后重试", "檔案系統工作未能啟動，請稍後重試", "ファイルシステム処理を開始できませんでした。後で再試行してください", "파일 시스템 작업을 시작하지 못했습니다. 나중에 다시 시도하세요", "تعذر بدء مهمة الملفات؛ حاول لاحقًا"],
    TaskTimedOut => ["The operation timed out and may still be running; its outcome is not yet known", "操作等待超时，但可能仍在运行，结果尚不确定", "操作等待逾時，但可能仍在執行，結果尚不確定", "操作の待機がタイムアウトしました。まだ実行中の可能性があり、結果は未確定です", "작업 대기 시간이 초과되었습니다. 계속 실행 중일 수 있으며 결과는 아직 알 수 없습니다", "انتهت المهلة وقد تستمر العملية؛ نتيجتها غير معروفة بعد"],
    WorkerFailed => ["Background worker failed", "后台工作线程失败", "背景工作執行緒失敗", "バックグラウンド処理が失敗しました", "백그라운드 작업 실패", "فشل العامل في الخلفية"],
    AutoSavePaused => ["Automatic saves are paused until an explicit save succeeds; a previous write may be incomplete", "自动保存已暂停，需手动保存成功后恢复；上次写入可能尚未完成", "自動儲存已暫停，需手動儲存成功後恢復；上次寫入可能尚未完成", "明示的な保存が成功するまで自動保存は停止します。以前の書き込みが未完了の可能性があります", "수동 저장이 성공할 때까지 자동 저장이 중지됩니다. 이전 쓰기가 완료되지 않았을 수 있습니다", "الحفظ التلقائي متوقف حتى نجاح حفظ يدوي؛ قد تكون الكتابة السابقة غير مكتملة"],
    SavePending => ["A previous save is still running; wait until its outcome is known before saving again", "上次保存仍在运行，请等待结果确定后再保存", "上次儲存仍在執行，請等待結果確定後再儲存", "前の保存が実行中です。結果が確定してから再保存してください", "이전 저장이 진행 중입니다. 결과가 확인된 후 다시 저장하세요", "الحفظ السابق مستمر؛ انتظر نتيجته قبل الحفظ مجددًا"],
    WriteFallbackFailed => ["Atomic write and direct-write fallback both failed", "原子写入和直接写入回退均失败", "原子寫入和直接寫入備援均失敗", "アトミック書き込みと直接書き込みの両方が失敗しました", "원자적 쓰기와 직접 쓰기 모두 실패했습니다", "فشلت الكتابة الذرية والكتابة المباشرة البديلة"],
    RecoveryRetained => ["Move failed; the destination is retained for recovery and the source was not fully removed", "移动失败；目标副本已保留以便恢复，源文件未完全移除", "移動失敗；目標副本已保留以便復原，來源檔案未完全移除", "移動に失敗しました。復元用の移動先を保持し、移動元は完全には削除されていません", "이동 실패. 복구용 대상이 보존되었으며 원본이 완전히 제거되지 않았습니다", "فشل النقل؛ الوجهة محفوظة للاسترداد ولم يُحذف المصدر بالكامل"],
    MoveFallbackFailed => ["Rename and copy fallback failed", "重命名和复制回退失败", "重新命名和複製備援失敗", "名前変更とコピーの代替処理が失敗しました", "이름 변경 및 복사 대체 작업 실패", "فشلت إعادة التسمية والنسخ البديل"],
    CleanupFailed => ["Could not clean up the incomplete destination", "无法清理未完成的目标副本", "無法清理未完成的目標副本", "未完了の移動先を削除できません", "불완전한 대상을 정리할 수 없습니다", "تعذر تنظيف الوجهة غير المكتملة"],
    NotDirectory => ["The selected path is not a directory", "所选路径不是目录", "所選路徑不是目錄", "選択したパスはディレクトリではありません", "선택한 경로가 디렉터리가 아닙니다", "المسار المحدد ليس مجلدًا"],
    NotFile => ["The selected path is not a file", "所选路径不是文件", "所選路徑不是檔案", "選択したパスはファイルではありません", "선택한 경로가 파일이 아닙니다", "المسار المحدد ليس ملفًا"],
    ParentMissing => ["The file has no parent directory", "文件没有父目录", "檔案沒有上層目錄", "ファイルに親ディレクトリがありません", "파일에 상위 디렉터리가 없습니다", "ليس للملف مجلد أصل"],
    AbsolutePathRequired => ["An absolute path is required", "需要绝对路径", "需要絕對路徑", "絶対パスが必要です", "절대 경로가 필요합니다", "مطلوب مسار مطلق"],
    OutsideWorkspace => ["The file is outside the current workspace", "文件位于当前工作区之外", "檔案位於目前工作區之外", "ファイルは現在のワークスペース外にあります", "파일이 현재 작업 공간 밖에 있습니다", "الملف خارج مساحة العمل الحالية"],
    AttachmentOutsideBase => ["Attachment directory escapes the selected base folder", "附件目录超出所选基础目录", "附件目錄超出所選基礎目錄", "添付フォルダーが選択した基準フォルダー外にあります", "첨부 디렉터리가 선택한 기본 폴더를 벗어납니다", "مجلد المرفقات خارج المجلد الأساسي المحدد"],
    FolderEmpty => ["Attachment folder cannot be empty", "附件目录不能为空", "附件目錄不能為空", "添付フォルダーを空にできません", "첨부 폴더는 비워 둘 수 없습니다", "لا يمكن أن يكون مجلد المرفقات فارغًا"],
    RelativeFolderRequired => ["Attachment folder must be a relative path without '..'", "附件目录必须是相对路径且不能包含“..”", "附件目錄必須是相對路徑且不能包含「..」", "添付フォルダーには「..」を含まない相対パスが必要です", "첨부 폴더는 '..' 없는 상대 경로여야 합니다", "يجب أن يكون مجلد المرفقات مسارًا نسبيًا دون '..'"],
    RelativePathRequired => ["A relative path is required", "需要相对路径", "需要相對路徑", "相対パスが必要です", "상대 경로가 필요합니다", "مطلوب مسار نسبي"],
    UnsafeDelete => ["Cannot delete a filesystem root, current directory, parent path, or empty path", "不能删除文件系统根目录、当前目录、父路径或空路径", "不能刪除檔案系統根目錄、目前目錄、上層路徑或空路徑", "ルート、現在のディレクトリ、親パス、空のパスは削除できません", "루트, 현재 디렉터리, 상위 경로 또는 빈 경로는 삭제할 수 없습니다", "لا يمكن حذف الجذر أو المجلد الحالي أو الأصل أو مسار فارغ"],
    VolumeProbe => ["Could not determine the volume type", "无法确定卷类型", "無法確定磁碟區類型", "ボリュームの種類を判定できません", "볼륨 유형을 확인할 수 없습니다", "تعذر تحديد نوع وحدة التخزين"],
    TrashFailed => ["Could not move the item to Trash", "无法将项目移至废纸篓或回收站", "無法將項目移至垃圾桶或資源回收筒", "項目をゴミ箱に移動できません", "항목을 휴지통으로 옮길 수 없습니다", "تعذر نقل العنصر إلى سلة المحذوفات"],
    NetworkDeleteFailed => ["Permanent deletion on the network volume failed", "网络卷上的永久删除失败", "網路磁碟區上的永久刪除失敗", "ネットワークボリュームでの完全削除に失敗しました", "네트워크 볼륨에서 영구 삭제 실패", "فشل الحذف الدائم على وحدة التخزين الشبكية"],
    ClipboardFailed => ["Could not access or write the system clipboard", "无法访问或写入系统剪贴板", "無法存取或寫入系統剪貼簿", "システムクリップボードへのアクセスまたは書き込みができません", "시스템 클립보드에 접근하거나 쓸 수 없습니다", "تعذر الوصول إلى حافظة النظام أو الكتابة فيها"],
    HelperUnavailable => ["Required system helper is unavailable; install it and try again", "所需的系统工具不可用，请安装后重试", "所需的系統工具無法使用，請安裝後重試", "必要なシステムツールがありません。インストールして再試行してください", "필요한 시스템 도구가 없습니다. 설치 후 다시 시도하세요", "أداة النظام المطلوبة غير متاحة؛ ثبّتها وحاول مجددًا"],
    UnsafeLink => ["Refused to open an unsafe link scheme", "已拒绝打开不安全的链接协议", "已拒絕開啟不安全的連結協定", "安全でないリンクスキームを拒否しました", "안전하지 않은 링크 스킴 열기를 거부했습니다", "رُفض فتح بروتوكول رابط غير آمن"],
    SystemOpenFailed => ["The system application could not open the file or link", "系统应用无法打开文件或链接", "系統應用程式無法開啟檔案或連結", "システムアプリでファイルまたはリンクを開けません", "시스템 앱이 파일 또는 링크를 열 수 없습니다", "تعذر على تطبيق النظام فتح الملف أو الرابط"],
    InvalidHistory => ["Undo history is invalid or incomplete", "撤销历史无效或不完整", "復原歷程無效或不完整", "取り消し履歴が無効または不完全です", "실행 취소 기록이 잘못되었거나 불완전합니다", "سجل التراجع غير صالح أو غير مكتمل"],
    FileOpenDelivery => ["Could not deliver files to the running application", "无法将文件发送到正在运行的应用", "無法將檔案傳送至執行中的應用程式", "実行中のアプリにファイルを渡せません", "실행 중인 앱에 파일을 전달할 수 없습니다", "تعذر إرسال الملفات إلى التطبيق قيد التشغيل"],
    HeifRequired => ["HEIC/AVIF decoding requires system libheif and HEVC/AV1 decoder plugins", "解码 HEIC/AVIF 需要系统 libheif 和 HEVC/AV1 解码插件", "解碼 HEIC/AVIF 需要系統 libheif 和 HEVC/AV1 解碼外掛", "HEIC/AVIF のデコードには libheif と HEVC/AV1 プラグインが必要です", "HEIC/AVIF 디코딩에는 libheif 및 HEVC/AV1 플러그인이 필요합니다", "يتطلب فك HEIC/AVIF ‏libheif وملحقات HEVC/AV1"],
    WindowsHeifRequired => ["Install HEIF Image Extensions and the required HEVC or AV1 Video Extensions to decode this image", "请安装 HEIF 图像扩展及所需的 HEVC 或 AV1 视频扩展以解码此图片", "請安裝 HEIF 影像延伸模組及所需的 HEVC 或 AV1 視訊延伸模組以解碼此圖片", "この画像には HEIF Image Extensions と HEVC または AV1 Video Extensions が必要です", "이 이미지를 디코딩하려면 HEIF Image Extensions 및 필요한 HEVC 또는 AV1 Video Extensions를 설치하세요", "ثبّت HEIF Image Extensions وامتدادات HEVC أو AV1 المطلوبة"],
    InvalidImageData => ["Invalid image data or image URL", "图片数据或图片 URL 无效", "圖片資料或圖片 URL 無效", "画像データまたは画像 URL が無効です", "이미지 데이터 또는 URL이 잘못되었습니다", "بيانات الصورة أو عنوانها غير صالح"],
    DownloadImage => ["Download image", "下载图片", "下載圖片", "画像をダウンロード", "이미지 다운로드", "تنزيل الصورة"],
    PrepareExport => ["Prepare document export", "准备文档导出", "準備文件匯出", "文書のエクスポートを準備", "문서 내보내기 준비", "تحضير تصدير المستند"],
    SaveExport => ["Save exported file", "保存导出文件", "儲存匯出檔案", "エクスポートファイルを保存", "내보낸 파일 저장", "حفظ الملف المُصدّر"],
    ProfileFailed => ["Runtime profiling failed", "运行时性能分析失败", "執行時效能分析失敗", "実行時プロファイリングに失敗しました", "런타임 프로파일링 실패", "فشل تحليل أداء التشغيل"],
    InvalidSetting => ["Invalid setting value", "设置值无效", "設定值無效", "設定値が無効です", "설정값이 잘못되었습니다", "قيمة إعداد غير صالحة"],
    InvalidShortcut => ["Invalid keyboard shortcut", "键盘快捷键无效", "鍵盤快捷鍵無效", "キーボードショートカットが無効です", "키보드 단축키가 잘못되었습니다", "اختصار لوحة المفاتيح غير صالح"],
    DuplicateShortcut => ["Keyboard shortcut is assigned to multiple commands", "键盘快捷键分配给了多个命令", "鍵盤快捷鍵指派給了多個指令", "同じショートカットが複数のコマンドに割り当てられています", "단축키가 여러 명령에 할당되었습니다", "اختصار لوحة المفاتيح مُعين لأوامر متعددة"],
    UnknownCommand => ["Unknown command", "未知命令", "未知指令", "不明なコマンド", "알 수 없는 명령", "أمر غير معروف"]
}

impl fmt::Display for RuntimeText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.text(language()))
    }
}
impl std::error::Error for RuntimeText {}

#[derive(Debug)]
pub struct RuntimeMessage {
    pub key: RuntimeText,
    pub details: Vec<String>,
}

impl RuntimeMessage {
    pub fn render(&self, language: UiLanguage) -> String {
        let mut text = self.key.text(language).to_string();
        for detail in &self.details {
            text.push_str(": ");
            text.push_str(detail);
        }
        text
    }
}
impl fmt::Display for RuntimeMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.render(language()))
    }
}
impl std::error::Error for RuntimeMessage {}

#[macro_export]
macro_rules! rt {
    ($key:ident $(, $detail:expr)* $(,)?) => {
        $crate::runtime::RuntimeMessage {
            key: $crate::runtime::RuntimeText::$key,
            details: vec![$(($detail).to_string()),*],
        }
    };
}
pub use rt;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn runtime_messages_translate_all_languages_and_preserve_details() {
        for key in RuntimeText::ALL {
            for &locale in UiLanguage::supported() {
                assert!(!key.text(locale).is_empty());
                if locale != UiLanguage::English {
                    assert_ne!(
                        key.text(locale),
                        key.text(UiLanguage::English),
                        "{key:?} {locale:?}"
                    );
                }
            }
        }
        let message = rt!(
            FileMissing,
            "/notes/Another export is still running.md",
            "OS error 13"
        );
        let text = message.render(UiLanguage::ChineseSimplified);
        assert!(text.starts_with("未找到"));
        assert!(text.contains("/notes/Another export is still running.md"));
        assert!(text.ends_with("OS error 13"));
        assert_eq!(
            rt!(ExportBusy).render(UiLanguage::ChineseSimplified),
            "另一个导出任务仍在进行中，请等待完成"
        );
    }
}
