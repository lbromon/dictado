//! The interface's texts. A new language is one more row in LANGS and in TEXTS.
use crate::settings::UI;
use std::sync::atomic::Ordering::SeqCst;
use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;

/// Code, and its own name.
pub const LANGS: [(&str, &str); 12] = [
    ("en", "English"),
    ("es", "Español"),
    ("de", "Deutsch"),
    ("fr", "Français"),
    ("it", "Italiano"),
    ("pt", "Português"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
    ("tr", "Türkçe"),
    ("ru", "Русский"),
    ("zh", "简体中文"),
    ("ja", "日本語"),
];

#[derive(Clone, Copy)]
#[rustfmt::skip]
pub enum T {
    History, Settings, Today, Yesterday, Empty, HowHold, HowFree, NoMatch,
    Languages, LanguagesNote, Live, Save, SaveNote, Autostart, Interface, AsWindows, Clear, ClearSure,
    Open, CopyLast, Quit, NoMic, NoModel, Failed, Nothing, NoPaste,
    Models, ModelsNote, AddLanguage, NoDownload, DeleteSure,
    Detect,
}

const N: usize = T::Detect as usize + 1;

#[rustfmt::skip]
const TEXTS: [[&str; N]; LANGS.len()] = [
    ["History", "Settings", "Today", "Yesterday", "Nothing dictated yet", "Hold Ctrl+Win, talk, let go", "Ctrl+Win+Space: hands-free · Esc: discard", "No matches",
     "Languages you speak", "The fewer you choose, the better it tells them apart.", "Show the text while I talk", "Save what I dictate", "Only on this PC.", "Start with Windows", "Interface language", "Same as Windows", "Delete history", "Click again to delete everything",
     "Open", "Copy last dictation", "Quit", "No microphone", "The speech model did not load", "Transcription failed", "Nothing heard", "Could not paste. It is in the history",
     "Voice models", "Only those of your chosen languages use memory.", "Add a language", "Download failed", "Click again to delete", "Detect the language"],
    ["Historial", "Ajustes", "Hoy", "Ayer", "Aún no has dictado nada", "Mantén Ctrl+Win, habla y suelta", "Ctrl+Win+Espacio: manos libres · Esc: descartar", "Sin resultados",
     "Idiomas en los que hablas", "Cuantos menos elijas, mejor los distingue.", "Mostrar el texto mientras hablo", "Guardar lo que dicto", "Solo en este PC.", "Iniciar con Windows", "Idioma de la interfaz", "El de Windows", "Borrar historial", "Pulsa otra vez para borrarlo todo",
     "Abrir", "Copiar último dictado", "Salir", "No hay micrófono", "No se pudo cargar el modelo de voz", "Falló la transcripción", "No se ha oído nada", "No se pudo pegar. Está en el historial",
     "Modelos de voz", "Solo ocupan memoria los de los idiomas elegidos.", "Añadir un idioma", "Falló la descarga", "Pulsa otra vez para borrarlo", "Detectar el idioma"],
    ["Verlauf", "Einstellungen", "Heute", "Gestern", "Noch nichts diktiert", "Strg+Win halten, sprechen, loslassen", "Strg+Win+Leertaste: freihändig · Esc: verwerfen", "Keine Treffer",
     "Sprachen, die du sprichst", "Je weniger, desto sicherer die Erkennung.", "Text beim Sprechen anzeigen", "Diktate speichern", "Nur auf diesem PC.", "Mit Windows starten", "Sprache der Oberfläche", "Wie Windows", "Verlauf löschen", "Zum Löschen noch einmal klicken",
     "Öffnen", "Letztes Diktat kopieren", "Beenden", "Kein Mikrofon", "Sprachmodell nicht geladen", "Transkription fehlgeschlagen", "Nichts gehört", "Einfügen ging nicht. Text ist im Verlauf",
     "Sprachmodelle", "Nur die der gewählten Sprachen belegen Arbeitsspeicher.", "Sprache hinzufügen", "Download fehlgeschlagen", "Zum Löschen noch einmal klicken", "Sprache erkennen"],
    ["Historique", "Réglages", "Aujourd’hui", "Hier", "Aucune dictée pour l’instant", "Maintenez Ctrl+Win, parlez, relâchez", "Ctrl+Win+Espace : mains libres · Échap : annuler", "Aucun résultat",
     "Langues que vous parlez", "Moins il y en a, mieux elles sont reconnues.", "Afficher le texte pendant que je parle", "Enregistrer mes dictées", "Uniquement sur ce PC.", "Démarrer avec Windows", "Langue de l’interface", "Celle de Windows", "Effacer l’historique", "Cliquez encore pour tout effacer",
     "Ouvrir", "Copier la dernière dictée", "Quitter", "Aucun microphone", "Modèle vocal non chargé", "Échec de la transcription", "Rien entendu", "Collage impossible. Voir l’historique",
     "Modèles vocaux", "Seuls ceux des langues choisies occupent la mémoire.", "Ajouter une langue", "Échec du téléchargement", "Cliquez encore pour supprimer", "Détecter la langue"],
    ["Cronologia", "Impostazioni", "Oggi", "Ieri", "Ancora nessuna dettatura", "Tieni premuto Ctrl+Win, parla, rilascia", "Ctrl+Win+Spazio: mani libere · Esc: annulla", "Nessun risultato",
     "Lingue che parli", "Meno ne scegli, meglio le distingue.", "Mostra il testo mentre parlo", "Salva ciò che detto", "Solo su questo PC.", "Avvia con Windows", "Lingua dell’interfaccia", "Come Windows", "Elimina cronologia", "Clicca di nuovo per eliminare tutto",
     "Apri", "Copia ultima dettatura", "Esci", "Nessun microfono", "Modello vocale non caricato", "Trascrizione non riuscita", "Non si è sentito nulla", "Impossibile incollare. È nella cronologia",
     "Modelli vocali", "Occupano memoria solo quelli delle lingue scelte.", "Aggiungi una lingua", "Download non riuscito", "Clicca di nuovo per eliminare", "Rileva la lingua"],
    ["Histórico", "Definições", "Hoje", "Ontem", "Ainda não há ditados", "Mantenha Ctrl+Win, fale e solte", "Ctrl+Win+Espaço: mãos livres · Esc: descartar", "Sem resultados",
     "Idiomas que você fala", "Quanto menos escolher, melhor os distingue.", "Mostrar o texto enquanto falo", "Guardar o que dito", "Apenas neste PC.", "Iniciar com o Windows", "Idioma da interface", "O do Windows", "Apagar histórico", "Clique de novo para apagar tudo",
     "Abrir", "Copiar último ditado", "Sair", "Sem microfone", "O modelo de voz não carregou", "A transcrição falhou", "Não se ouviu nada", "Não foi possível colar. Está no histórico",
     "Modelos de voz", "Só ocupam memória os dos idiomas escolhidos.", "Adicionar um idioma", "A transferência falhou", "Clique de novo para apagar", "Detetar o idioma"],
    ["Geschiedenis", "Instellingen", "Vandaag", "Gisteren", "Nog niets gedicteerd", "Houd Ctrl+Win vast, praat, laat los", "Ctrl+Win+Spatie: handsfree · Esc: annuleren", "Geen resultaten",
     "Talen die je spreekt", "Hoe minder, hoe beter ze herkend worden.", "Tekst tonen terwijl ik praat", "Dictaten bewaren", "Alleen op deze pc.", "Starten met Windows", "Taal van de interface", "Zoals Windows", "Geschiedenis wissen", "Klik nogmaals om alles te wissen",
     "Openen", "Laatste dictaat kopiëren", "Afsluiten", "Geen microfoon", "Spraakmodel niet geladen", "Transcriptie mislukt", "Niets gehoord", "Plakken mislukt. Zie de geschiedenis",
     "Spraakmodellen", "Alleen die van je gekozen talen gebruiken geheugen.", "Taal toevoegen", "Downloaden mislukt", "Klik nogmaals om te wissen", "Taal herkennen"],
    ["Historia", "Ustawienia", "Dzisiaj", "Wczoraj", "Nic jeszcze nie podyktowano", "Przytrzymaj Ctrl+Win, mów, puść", "Ctrl+Win+Spacja: bez trzymania · Esc: odrzuć", "Brak wyników",
     "Języki, którymi mówisz", "Im mniej, tym pewniejsze rozpoznawanie.", "Pokazuj tekst, gdy mówię", "Zapisuj, co dyktuję", "Tylko na tym komputerze.", "Uruchamiaj z systemem Windows", "Język interfejsu", "Taki jak w Windows", "Usuń historię", "Kliknij ponownie, aby usunąć wszystko",
     "Otwórz", "Kopiuj ostatnie dyktando", "Zakończ", "Brak mikrofonu", "Nie wczytano modelu mowy", "Transkrypcja nie powiodła się", "Nic nie usłyszano", "Nie można wkleić. Tekst jest w historii",
     "Modele mowy", "Pamięć zajmują tylko modele wybranych języków.", "Dodaj język", "Pobieranie nie powiodło się", "Kliknij ponownie, aby usunąć", "Wykrywaj język"],
    ["Geçmiş", "Ayarlar", "Bugün", "Dün", "Henüz bir şey dikte edilmedi", "Ctrl+Win basılı tut, konuş, bırak", "Ctrl+Win+Boşluk: eller serbest · Esc: iptal", "Sonuç yok",
     "Konuştuğun diller", "Ne kadar az seçersen o kadar iyi ayırt eder.", "Konuşurken metni göster", "Dikte ettiklerimi kaydet", "Yalnızca bu bilgisayarda.", "Windows ile başlat", "Arayüz dili", "Windows ile aynı", "Geçmişi sil", "Hepsini silmek için tekrar tıkla",
     "Aç", "Son dikteyi kopyala", "Çıkış", "Mikrofon yok", "Konuşma modeli yüklenemedi", "Yazıya dökülemedi", "Hiçbir şey duyulmadı", "Yapıştırılamadı. Metin geçmişte",
     "Ses modelleri", "Yalnızca seçili dillerin modelleri bellek kullanır.", "Dil ekle", "İndirilemedi", "Silmek için tekrar tıkla", "Dili algıla"],
    ["История", "Настройки", "Сегодня", "Вчера", "Пока ничего не надиктовано", "Удерживайте Ctrl+Win, говорите, отпустите", "Ctrl+Win+Пробел: без рук · Esc: отменить", "Ничего не найдено",
     "Языки, на которых вы говорите", "Чем их меньше, тем точнее распознавание.", "Показывать текст, пока я говорю", "Сохранять надиктованное", "Только на этом компьютере.", "Запускать вместе с Windows", "Язык интерфейса", "Как в Windows", "Удалить историю", "Нажмите ещё раз, чтобы удалить всё",
     "Открыть", "Копировать последнюю диктовку", "Выход", "Нет микрофона", "Модель речи не загрузилась", "Не удалось распознать", "Ничего не слышно", "Не удалось вставить. Текст в истории",
     "Модели речи", "Память занимают только модели выбранных языков.", "Добавить язык", "Не удалось скачать", "Нажмите ещё раз, чтобы удалить", "Определять язык"],
    ["历史记录", "设置", "今天", "昨天", "还没有听写内容", "按住 Ctrl+Win 说话，然后松开", "Ctrl+Win+空格：免按住 · Esc：放弃", "没有匹配结果",
     "你说的语言", "选得越少，识别越准确。", "说话时显示文字", "保存听写内容", "仅保存在这台电脑上。", "随 Windows 启动", "界面语言", "与 Windows 相同", "删除历史记录", "再次点击以全部删除",
     "打开", "复制上次听写", "退出", "没有麦克风", "语音模型加载失败", "转写失败", "没有听到声音", "无法粘贴，内容已在历史记录中",
     "语音模型", "只有所选语言的模型占用内存。", "添加语言", "下载失败", "再次点击以删除", "自动识别语言"],
    ["履歴", "設定", "今日", "昨日", "まだ何も口述していません", "Ctrl+Win を押しながら話し、離します", "Ctrl+Win+スペース：ハンズフリー · Esc：破棄", "見つかりません",
     "話す言語", "少ないほど正確に聞き分けます。", "話している間に文字を表示", "口述した内容を保存", "この PC にのみ保存します。", "Windows と同時に起動", "表示言語", "Windows と同じ", "履歴を削除", "もう一度クリックするとすべて削除します",
     "開く", "最後の口述をコピー", "終了", "マイクがありません", "音声モデルを読み込めませんでした", "文字起こしに失敗しました", "何も聞こえませんでした", "貼り付けできません。履歴にあります",
     "音声モデル", "選んだ言語のモデルだけがメモリを使います。", "言語を追加", "ダウンロードに失敗しました", "もう一度クリックすると削除します", "言語を自動検出"],
];

/// Of Windows, like "es-ES".
pub fn locale() -> String {
    let mut b = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(b.as_mut_ptr(), 85) };
    String::from_utf16_lossy(&b[..(n - 1).max(0) as usize])
}

pub fn index() -> usize {
    match UI.load(SeqCst) {
        0 => {
            let l = locale();
            LANGS.iter().position(|x| Some(x.0) == l.split('-').next()).unwrap_or(0)
        }
        i => i - 1,
    }
}

/// For dates and times: Windows's own where it is the same language (it knows the country).
pub fn date_locale() -> String {
    let (l, code) = (locale(), LANGS[index()].0);
    if l.split('-').next() == Some(code) { l } else { code.into() }
}

pub fn t(x: T) -> &'static str {
    TEXTS[index()][x as usize]
}
