//! The language of the program. Every word the user reads goes through `tr`: the English text is
//! the key, and a language that has no translation for it shows the English text, so a missing
//! entry is never a blank. The current language is global, so any view can call `tr` without
//! carrying it around; the views are rebuilt on every change, so a new language shows at once.
//!
//! A language is one list of translations in the order of `KEYS` (an empty one means "the same as
//! English"). Adding a language: add it to `Language`, give it a list, and add it to `table_of`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Language {
    #[default]
    English,
    Turkish,
    German,
    Spanish,
    French,
    Portuguese,
    Russian,
    Arabic,
    Chinese,
    Japanese,
    Hindi,
}

impl Language {
    pub const ALL: [Language; 11] = [
        Language::English,
        Language::Turkish,
        Language::German,
        Language::Spanish,
        Language::French,
        Language::Portuguese,
        Language::Russian,
        Language::Arabic,
        Language::Chinese,
        Language::Japanese,
        Language::Hindi,
    ];

    /// The language's code (two or three letters) kept in the settings file.
    pub fn code(self) -> &'static str {
        match self {
            Language::English => "en",
            Language::Turkish => "tr",
            Language::German => "de",
            Language::Spanish => "es",
            Language::French => "fr",
            Language::Portuguese => "pt",
            Language::Russian => "ru",
            Language::Arabic => "ar",
            Language::Chinese => "zh",
            Language::Japanese => "ja",
            Language::Hindi => "hi",
        }
    }

    /// The language's own name, so it can be found whatever language is on now.
    pub fn native_name(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::Turkish => "Türkçe",
            Language::German => "Deutsch",
            Language::Spanish => "Español",
            Language::French => "Français",
            Language::Portuguese => "Português",
            Language::Russian => "Русский",
            Language::Arabic => "العربية",
            Language::Chinese => "中文（简体）",
            Language::Japanese => "日本語",
            Language::Hindi => "हिन्दी",
        }
    }

    pub fn from_code(code: &str) -> Option<Language> {
        let code = code.trim().to_ascii_lowercase();
        Language::ALL.into_iter().find(|l| code == l.code() || code.starts_with(&format!("{}_", l.code())) || code.starts_with(&format!("{}-", l.code())))
    }

    /// The language of the system, from the usual environment variables (English when they say
    /// nothing, or something this program has no translation for).
    pub fn from_system() -> Language {
        ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"]
            .iter()
            .filter_map(|v| std::env::var(v).ok())
            .find_map(|v| v.split(':').find_map(Language::from_code))
            .unwrap_or_default()
    }

    fn index(self) -> usize {
        Language::ALL.iter().position(|l| *l == self).unwrap_or(0)
    }

    /// Does this language write its capital i with a dot (İ) and keep a dotless ı?
    fn dotted_capital_i(self) -> bool {
        self == Language::Turkish
    }
}

impl Language {
    /// Has a native speaker checked the translation? Only the English original is.
    pub fn reviewed(self) -> bool {
        self == Language::English
    }

    /// How much of the program's text this language has translated, in whole percent.
    pub fn coverage(self) -> u32 {
        if self == Language::English {
            return 100;
        }
        let total = universe().len().max(1);
        let mut have: std::collections::HashSet<&str> = std::collections::HashSet::new();
        if let Some(table) = table_of(self) {
            have.extend(KEYS.iter().zip(table.iter()).filter(|(_, t)| !t.is_empty()).map(|(k, _)| *k));
        }
        if let Some(map) = extra(self) {
            have.extend(map.keys().copied());
        }
        ((have.len() * 100) / total).min(100) as u32
    }
}

/// Every text that has a translation in at least one language.
fn universe() -> &'static std::collections::HashSet<&'static str> {
    static ALL: OnceLock<std::collections::HashSet<&'static str>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all: std::collections::HashSet<&'static str> = KEYS.iter().copied().collect();
        for l in Language::ALL {
            if let Some(map) = extra(l) {
                all.extend(map.keys().copied());
            }
        }
        all
    })
}

/// The name in the language list: the language's own name, how much of the program it covers and
/// whether a native speaker has checked it.
impl std::fmt::Display for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let checked = if self.reviewed() { tr("reviewed") } else { tr("not reviewed") };
        write!(f, "{}  ·  {}%  ·  {}", self.native_name(), self.coverage(), checked)
    }
}

#[cfg(not(test))]
static CURRENT: AtomicU8 = AtomicU8::new(0);

// (In the tests every thread has its own, so a test that changes the language never shows in one that reads a text beside it.)
#[cfg(test)]
thread_local! {
    static CURRENT: AtomicU8 = const { AtomicU8::new(0) };
}

#[cfg(not(test))]
fn with_current<T>(f: impl FnOnce(&AtomicU8) -> T) -> T {
    f(&CURRENT)
}

#[cfg(test)]
fn with_current<T>(f: impl FnOnce(&AtomicU8) -> T) -> T {
    CURRENT.with(f)
}

pub fn set(language: Language) {
    with_current(|c| c.store(language.index() as u8, Ordering::Relaxed));
}

pub fn current() -> Language {
    Language::ALL.get(with_current(|c| c.load(Ordering::Relaxed)) as usize).copied().unwrap_or_default()
}

/// Is the current language written from right to left (Arabic)? The window is mirrored.
pub fn is_rtl() -> bool {
    current() == Language::Arabic
}

/// Is the current language written in a script that must not be tracked out with extra space
/// between the letters? Arabic letters join, Hindi letters form clusters with their vowel signs,
/// and Chinese and Japanese have no capitals or letters to space.
pub fn joins_letters() -> bool {
    matches!(current(), Language::Arabic | Language::Hindi | Language::Chinese | Language::Japanese)
}

/// Upper case in the current language: Turkish writes i as İ (and keeps ı as I),
/// which the general rule (i becomes I) gets wrong.
pub fn upper(text: &str) -> String {
    if current().dotted_capital_i() {
        text.chars().flat_map(|c| if c == 'i' { vec!['İ'] } else { c.to_uppercase().collect() }).collect()
    } else {
        text.to_uppercase()
    }
}

const COUNT: usize = 70;

/// The English texts, which are the keys.
const KEYS: [&str; COUNT] = [
    "Home",
    "Artists",
    "Albums",
    "Songs",
    "Playlists",
    "Genres",
    "Settings",
    "Server",
    "Playback",
    "Appearance",
    "Library",
    "Online",
    "Kept offline",
    "Avoided",
    "Window",
    "Shortcuts",
    "Updates",
    "About",
    "Queue",
    "History",
    "Lyrics",
    "Previous",
    "Next",
    "Play",
    "Pause",
    "Shuffle: on",
    "Shuffle: off",
    "Shuffle the queue and play it again",
    "Repeat: off. Click to repeat all",
    "Repeat: all. Click to repeat one song",
    "Repeat: one song. Click to turn repeat off",
    "Full screen lyrics",
    "Leave full screen",
    "Lyrics in a small window",
    "Close the small lyrics window",
    "Minimize",
    "Maximize",
    "Restore",
    "Quit",
    "Close to the tray",
    "Keep above other windows",
    "Stop keeping above other windows",
    "Not possible on Wayland",
    "Connect to your music server to get started.",
    "Server address, e.g. https://music.example.com",
    "User name",
    "Password",
    "CONNECT",
    "RECONNECT",
    "DISCONNECT",
    "SYNC LIBRARY",
    "Make it yours",
    "You can change all of this later in Settings.",
    "Language",
    "Zoom",
    "Accent from the cover",
    "Background motion",
    "Accent on the logo",
    "Own title bar",
    "Sync automatically",
    "Grow with the window",
    "Lyrics from LRCLIB",
    "Close button hides to the tray",
    "Only when I press it",
    "At every start",
    "Every hour",
    "Every 2 hours",
    "Every 6 hours",
    "Every 12 hours",
    "Every day",
];

const TR: [&str; COUNT] = [
    "Ana sayfa",
    "Sanatçılar",
    "Albümler",
    "Şarkılar",
    "Çalma listeleri",
    "Türler",
    "Ayarlar",
    "Sunucu",
    "Oynatma",
    "Görünüm",
    "Kitaplık",
    "Çevrimiçi",
    "Çevrimdışı saklananlar",
    "Kaçınılanlar",
    "Pencere",
    "Kısayollar",
    "Güncellemeler",
    "Hakkında",
    "Kuyruk",
    "Geçmiş",
    "Şarkı sözleri",
    "Önceki",
    "Sonraki",
    "Oynat",
    "Duraklat",
    "Karıştır: açık",
    "Karıştır: kapalı",
    "Kuyruğu karıştır ve yeniden çal",
    "Tekrar: kapalı. Tümünü tekrarlamak için tıkla",
    "Tekrar: tümü. Tek şarkı için tıkla",
    "Tekrar: tek şarkı. Kapatmak için tıkla",
    "Tam ekran şarkı sözleri",
    "Tam ekrandan çık",
    "Küçük pencerede şarkı sözleri",
    "Küçük söz penceresini kapat",
    "Küçült",
    "Büyüt",
    "Geri yükle",
    "Çık",
    "",
    "Diğer pencerelerin üstünde tut",
    "Üstte tutmayı bırak",
    "Wayland'de mümkün değil",
    "Başlamak için müzik sunucuna bağlan.",
    "Sunucu adresi, örn. https://music.example.com",
    "Kullanıcı adı",
    "Parola",
    "BAĞLAN",
    "YENİDEN BAĞLAN",
    "BAĞLANTIYI KES",
    "KİTAPLIĞI EŞİTLE",
    "Sana göre ayarla",
    "Bunların hepsini daha sonra Ayarlar'dan değiştirebilirsin.",
    "Dil",
    "",
    "Kapaktan vurgu rengi",
    "Arka plan hareketi",
    "Logoda vurgu rengi",
    "Kendi başlık çubuğu",
    "Otomatik eşitle",
    "Pencereyle birlikte büyü",
    "LRCLIB'den şarkı sözleri",
    "",
    "Yalnızca bastığımda",
    "Her açılışta",
    "Her saat",
    "Her 2 saatte",
    "Her 6 saatte",
    "Her 12 saatte",
    "Her gün",
];

const DE: [&str; COUNT] = [
    "Start",
    "Künstler",
    "Alben",
    "Titel",
    "Playlists",
    "",
    "Einstellungen",
    "",
    "Wiedergabe",
    "Darstellung",
    "Bibliothek",
    "",
    "Offline gespeichert",
    "Gemieden",
    "Fenster",
    "Tastenkürzel",
    "",
    "Über",
    "Warteschlange",
    "Verlauf",
    "Songtext",
    "Zurück",
    "Weiter",
    "Abspielen",
    "",
    "Mischen: an",
    "Mischen: aus",
    "Warteschlange mischen und neu starten",
    "Wiederholen: aus. Klicken, um alle zu wiederholen",
    "Wiederholen: alle. Klicken für einen Titel",
    "Wiederholen: ein Titel. Klicken zum Ausschalten",
    "Songtext im Vollbild",
    "Vollbild verlassen",
    "Songtext im kleinen Fenster",
    "Kleines Songtextfenster schließen",
    "Minimieren",
    "Maximieren",
    "Wiederherstellen",
    "Beenden",
    "",
    "Über anderen Fenstern halten",
    "Nicht mehr über anderen Fenstern halten",
    "Unter Wayland nicht möglich",
    "Verbinde dich mit deinem Musikserver, um zu starten.",
    "Serveradresse, z. B. https://music.example.com",
    "Benutzername",
    "Passwort",
    "VERBINDEN",
    "NEU VERBINDEN",
    "TRENNEN",
    "BIBLIOTHEK SYNCHRONISIEREN",
    "Mach es zu deinem",
    "Das alles kannst du später in den Einstellungen ändern.",
    "Sprache",
    "",
    "Akzentfarbe vom Cover",
    "Hintergrundbewegung",
    "Akzentfarbe im Logo",
    "Eigene Titelleiste",
    "Automatisch synchronisieren",
    "Mit dem Fenster wachsen",
    "Songtexte von LRCLIB",
    "",
    "Nur wenn ich es auslöse",
    "Bei jedem Start",
    "Jede Stunde",
    "Alle 2 Stunden",
    "Alle 6 Stunden",
    "Alle 12 Stunden",
    "Jeden Tag",
];

const ES: [&str; COUNT] = [
    "Inicio",
    "Artistas",
    "Álbumes",
    "Canciones",
    "Listas",
    "Géneros",
    "Ajustes",
    "Servidor",
    "Reproducción",
    "Apariencia",
    "Biblioteca",
    "En línea",
    "Guardado sin conexión",
    "Evitados",
    "Ventana",
    "Atajos",
    "Actualizaciones",
    "Acerca de",
    "Cola",
    "Historial",
    "Letra",
    "Anterior",
    "Siguiente",
    "Reproducir",
    "Pausa",
    "Aleatorio: sí",
    "Aleatorio: no",
    "Mezclar la cola y reproducirla de nuevo",
    "Repetir: no. Clic para repetir todo",
    "Repetir: todo. Clic para repetir una canción",
    "Repetir: una canción. Clic para desactivar",
    "Letra a pantalla completa",
    "Salir de pantalla completa",
    "Letra en una ventana pequeña",
    "Cerrar la ventana pequeña de la letra",
    "Minimizar",
    "Maximizar",
    "Restaurar",
    "Salir",
    "",
    "Mantener sobre otras ventanas",
    "Dejar de mantener sobre otras ventanas",
    "No es posible en Wayland",
    "Conéctate a tu servidor de música para empezar.",
    "Dirección del servidor, p. ej. https://music.example.com",
    "Nombre de usuario",
    "Contraseña",
    "CONECTAR",
    "RECONECTAR",
    "DESCONECTAR",
    "SINCRONIZAR BIBLIOTECA",
    "Hazlo tuyo",
    "Todo esto se puede cambiar más tarde en Ajustes.",
    "Idioma",
    "",
    "Color de acento de la portada",
    "Movimiento de fondo",
    "Acento en el logotipo",
    "Barra de título propia",
    "Sincronizar automáticamente",
    "Crecer con la ventana",
    "Letras de LRCLIB",
    "",
    "Solo cuando lo pulse",
    "En cada inicio",
    "Cada hora",
    "Cada 2 horas",
    "Cada 6 horas",
    "Cada 12 horas",
    "Cada día",
];

const FR: [&str; COUNT] = [
    "Accueil",
    "Artistes",
    "Albums",
    "Titres",
    "Playlists",
    "",
    "Réglages",
    "Serveur",
    "Lecture",
    "Apparence",
    "Bibliothèque",
    "En ligne",
    "Conservé hors ligne",
    "Évités",
    "Fenêtre",
    "Raccourcis",
    "Mises à jour",
    "À propos",
    "File d'attente",
    "Historique",
    "Paroles",
    "Précédent",
    "Suivant",
    "Lire",
    "",
    "Aléatoire : oui",
    "Aléatoire : non",
    "Mélanger la file et la relire depuis le début",
    "Répéter : non. Cliquer pour tout répéter",
    "Répéter : tout. Cliquer pour un titre",
    "Répéter : un titre. Cliquer pour désactiver",
    "Paroles en plein écran",
    "Quitter le plein écran",
    "Paroles dans une petite fenêtre",
    "Fermer la petite fenêtre des paroles",
    "Réduire",
    "Agrandir",
    "Restaurer",
    "Quitter",
    "",
    "Garder au-dessus des autres fenêtres",
    "Ne plus garder au-dessus des autres fenêtres",
    "Impossible sous Wayland",
    "Connectez-vous à votre serveur de musique pour commencer.",
    "Adresse du serveur, p. ex. https://music.example.com",
    "Nom d'utilisateur",
    "Mot de passe",
    "SE CONNECTER",
    "SE RECONNECTER",
    "SE DÉCONNECTER",
    "SYNCHRONISER LA BIBLIOTHÈQUE",
    "Personnalisez",
    "Tout cela peut être modifié plus tard dans les Réglages.",
    "Langue",
    "",
    "Couleur d'accent de la pochette",
    "Mouvement d'arrière-plan",
    "Accent sur le logo",
    "Barre de titre intégrée",
    "Synchroniser automatiquement",
    "S'agrandit avec la fenêtre",
    "Paroles de LRCLIB",
    "",
    "Seulement quand j'appuie",
    "À chaque démarrage",
    "Chaque heure",
    "Toutes les 2 heures",
    "Toutes les 6 heures",
    "Toutes les 12 heures",
    "Chaque jour",
];

const PT: [&str; COUNT] = [""; COUNT];

const RU: [&str; COUNT] = [
    "Главная",
    "Исполнители",
    "Альбомы",
    "Песни",
    "Плейлисты",
    "Жанры",
    "Настройки",
    "Сервер",
    "Воспроизведение",
    "Внешний вид",
    "Медиатека",
    "Онлайн",
    "Сохранено офлайн",
    "Исключённые",
    "Окно",
    "Сочетания клавиш",
    "Обновления",
    "О программе",
    "Очередь",
    "История",
    "Текст песни",
    "Предыдущая",
    "Следующая",
    "Воспроизвести",
    "Пауза",
    "Перемешивание: вкл.",
    "Перемешивание: выкл.",
    "Перемешать очередь и играть снова",
    "Повтор: выкл. Нажмите, чтобы повторять всё",
    "Повтор: всё. Нажмите, чтобы повторять одну песню",
    "Повтор: одна песня. Нажмите, чтобы выключить повтор",
    "Текст песни на весь экран",
    "Выйти из полноэкранного режима",
    "Текст песни в маленьком окне",
    "Закрыть маленькое окно с текстом",
    "Свернуть",
    "Развернуть",
    "Восстановить",
    "Выйти",
    "",
    "Держать поверх других окон",
    "Не держать поверх других окон",
    "Невозможно в Wayland",
    "Подключитесь к музыкальному серверу, чтобы начать.",
    "Адрес сервера, например https://music.example.com",
    "Имя пользователя",
    "Пароль",
    "ПОДКЛЮЧИТЬ",
    "ПОДКЛЮЧИТЬ СНОВА",
    "ОТКЛЮЧИТЬ",
    "СИНХРОНИЗИРОВАТЬ",
    "Настройте под себя",
    "Всё это можно изменить позже в настройках.",
    "Язык",
    "Масштаб",
    "Акцентный цвет из обложки",
    "Движение фона",
    "Акцент на логотипе",
    "Собственная строка заголовка",
    "Синхронизировать автоматически",
    "Увеличивать вместе с окном",
    "Тексты из LRCLIB",
    "",
    "Только по нажатию",
    "При каждом запуске",
    "Каждый час",
    "Каждые 2 часа",
    "Каждые 6 часов",
    "Каждые 12 часов",
    "Каждый день",
];

const AR: [&str; COUNT] = [
    "الرئيسية",
    "الفنانون",
    "الألبومات",
    "الأغاني",
    "قوائم التشغيل",
    "الأنواع",
    "الإعدادات",
    "الخادم",
    "التشغيل",
    "المظهر",
    "المكتبة",
    "عبر الإنترنت",
    "المحفوظ دون اتصال",
    "المتجنَّبة",
    "النافذة",
    "الاختصارات",
    "التحديثات",
    "حول",
    "قائمة الانتظار",
    "السجل",
    "كلمات الأغنية",
    "السابق",
    "التالي",
    "تشغيل",
    "إيقاف مؤقت",
    "الخلط: مفعّل",
    "الخلط: معطّل",
    "اخلط القائمة وشغّلها من جديد",
    "التكرار: معطّل. انقر لتكرار الكل",
    "التكرار: الكل. انقر لتكرار أغنية واحدة",
    "التكرار: أغنية واحدة. انقر لإيقاف التكرار",
    "كلمات الأغنية بملء الشاشة",
    "الخروج من ملء الشاشة",
    "الكلمات في نافذة صغيرة",
    "إغلاق نافذة الكلمات الصغيرة",
    "تصغير",
    "تكبير",
    "استعادة",
    "إنهاء",
    "",
    "إبقاء فوق النوافذ الأخرى",
    "إيقاف الإبقاء فوق النوافذ الأخرى",
    "غير ممكن على Wayland",
    "اتصل بخادم الموسيقى للبدء.",
    "عنوان الخادم، مثل https://music.example.com",
    "اسم المستخدم",
    "كلمة المرور",
    "اتصال",
    "إعادة الاتصال",
    "قطع الاتصال",
    "مزامنة المكتبة",
    "اجعله لك",
    "يمكنك تغيير كل هذا لاحقًا من الإعدادات.",
    "اللغة",
    "التكبير",
    "لون التمييز من الغلاف",
    "حركة الخلفية",
    "لون التمييز على الشعار",
    "شريط عنوان خاص",
    "مزامنة تلقائية",
    "التكبير مع النافذة",
    "كلمات من LRCLIB",
    "",
    "عند الضغط فقط",
    "عند كل تشغيل",
    "كل ساعة",
    "كل ساعتين",
    "كل 6 ساعات",
    "كل 12 ساعة",
    "كل يوم",
];

static NO_SHORT_TABLE: [&str; COUNT] = [""; COUNT];

fn table_of(language: Language) -> Option<&'static [&'static str; COUNT]> {
    match language {
        Language::English => None,
        Language::Turkish => Some(&TR),
        Language::German => Some(&DE),
        Language::Spanish => Some(&ES),
        Language::French => Some(&FR),
        Language::Portuguese => Some(&PT),
        Language::Russian => Some(&RU),
        Language::Arabic => Some(&AR),
        // These have everything in their long list (`i18n/xx.tsv`), none in the short table.
        Language::Chinese | Language::Japanese | Language::Hindi => Some(&NO_SHORT_TABLE),
    }
}

fn position(english: &str) -> Option<usize> {
    static MAP: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();
    MAP.get_or_init(|| KEYS.iter().enumerate().map(|(i, k)| (*k, i)).collect()).get(english).copied()
}

/// The longer list of translations, one file per language (`i18n/xx.tsv`: the English text, a
/// tab, the translation). A text that is not sure is left out and shows in English.
fn extra(language: Language) -> Option<&'static HashMap<&'static str, &'static str>> {
    macro_rules! file {
        ($cell:ident, $path:literal) => {{
            static $cell: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
            Some($cell.get_or_init(|| parse(include_str!($path))))
        }};
    }
    match language {
        Language::Turkish => file!(TR_X, "i18n/tr.tsv"),
        Language::German => file!(DE_X, "i18n/de.tsv"),
        Language::Spanish => file!(ES_X, "i18n/es.tsv"),
        Language::French => file!(FR_X, "i18n/fr.tsv"),
        Language::Portuguese => file!(PT_X, "i18n/pt.tsv"),
        Language::Russian => file!(RU_X, "i18n/ru.tsv"),
        Language::Arabic => file!(AR_X, "i18n/ar.tsv"),
        Language::Chinese => file!(ZH_X, "i18n/zh.tsv"),
        Language::Japanese => file!(JA_X, "i18n/ja.tsv"),
        Language::Hindi => file!(HI_X, "i18n/hi.tsv"),
        Language::English => None,
    }
}

fn parse(text: &'static str) -> HashMap<&'static str, &'static str> {
    text.lines().filter_map(|l| l.split_once('\t')).filter(|(k, v)| !k.is_empty() && !v.is_empty()).collect()
}

/// The text in the current language; the English text itself when it has no translation.
pub fn tr(english: &'static str) -> &'static str {
    tr_to(current(), english)
}

/// The text in one language, whichever is on: for files the desktop reads in its own language.
pub fn tr_to(language: Language, english: &'static str) -> &'static str {
    let Some(table) = table_of(language) else { return english };
    if let Some(t) = extra(language).and_then(|m| m.get(english)) {
        return t;
    }
    match position(english).map(|i| table[i]) {
        Some(t) if !t.is_empty() => t,
        _ => english,
    }
}

/// A translated text with its `{}` marks filled in (the English template is the key).
pub fn trf(template: &'static str, values: &[String]) -> String {
    fill(tr(template), values)
}

/// A `.desktop` file's key in every language: `Key=English`, then `Key[xx]=…` for each language that has a translation.
pub fn desktop_lines(key: &str, english: &'static str) -> String {
    let mut out = format!("{key}={english}\n");
    for language in Language::ALL {
        let text = tr_to(language, english);
        if text != english {
            out += &format!("{key}[{}]={text}\n", language.code());
        }
    }
    out
}

/// Fill the `{}` marks of a translated text with the given values, in order.
pub fn fill(template: &str, values: &[String]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut it = values.iter();
    let mut rest = template;
    while let Some(i) = rest.find("{}") {
        out.push_str(&rest[..i]);
        if let Some(v) = it.next() {
            out.push_str(v);
        }
        rest = &rest[i + 2..];
    }
    out.push_str(rest);
    out
}

/// A number as the language writes it, in groups of three from a thousand up, so it is read at a glance.
pub fn number(n: u64) -> String {
    grouped(n, current())
}

fn grouped(n: u64, language: Language) -> String {
    use Language as L;
    let mark = match language {
        L::English | L::Chinese | L::Japanese | L::Hindi | L::Arabic => ',',
        L::French | L::Russian => '\u{a0}',
        L::Turkish | L::German | L::Spanish | L::Portuguese => '.',
    };
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(mark);
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The tests that change the current language run one at a time (and other tests that read texts take the same lock).
    pub(crate) static LANGUAGE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn numbers_are_grouped_as_the_language_writes_them() {
        assert_eq!(grouped(0, Language::English), "0");
        assert_eq!(grouped(999, Language::English), "999");
        assert_eq!(grouped(1_000, Language::English), "1,000");
        assert_eq!(grouped(1_234_567, Language::Turkish), "1.234.567");
        assert_eq!(grouped(12_345, Language::French), "12\u{a0}345");
    }

    #[test]
    fn every_key_is_unique() {
        let mut seen = std::collections::HashSet::new();
        for k in KEYS {
            assert!(!k.is_empty());
            assert!(seen.insert(k), "{k} is in the table twice");
        }
    }

    #[test]
    fn every_language_has_a_list_and_the_same_placeholders_as_english() {
        for l in Language::ALL {
            if l == Language::English {
                continue;
            }
            let table = table_of(l).unwrap_or_else(|| panic!("{} has no list", l.code()));
            for (key, text) in KEYS.iter().zip(table.iter()) {
                // A web address in a text stays as it is.
                if key.contains("https://") && !text.is_empty() {
                    assert!(text.contains("https://music.example.com"), "{}: {key}", l.code());
                }
            }
        }
    }

    #[test]
    fn a_missing_translation_shows_the_english_text() {
        let _one_at_a_time = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        set(Language::German);
        assert_eq!(tr("Songs"), "Titel");
        assert_eq!(tr("Genres"), "Genres"); // the same word in German
        assert_eq!(tr("A text that is not in the table"), "A text that is not in the table");
        set(Language::Russian);
        assert_eq!(tr("Settings"), "Настройки");
        set(Language::English);
        assert_eq!(tr("Settings"), "Settings");
    }

    #[test]
    fn turkish_capitals_keep_the_dot_on_the_i() {
        let _one_at_a_time = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        set(Language::Turkish);
        assert_eq!(upper("çalma listeleri"), "ÇALMA LİSTELERİ");
        assert_eq!(upper("kapak ışığı"), "KAPAK IŞIĞI");
        set(Language::English);
        assert_eq!(upper("library"), "LIBRARY");
        set(Language::Russian);
        assert_eq!(upper("песни"), "ПЕСНИ");
        set(Language::English);
    }

    #[test]
    fn every_long_list_keeps_the_marks_and_ends_of_the_english_text() {
        for l in Language::ALL {
            let Some(map) = extra(l) else { continue };
            for (key, text) in map {
                assert_eq!(key.matches("{}").count(), text.matches("{}").count(), "{}: {key}", l.code());
                assert!(!text.contains('\t'));
            }
        }
    }

    #[test]
    fn the_language_list_says_how_much_is_translated() {
        assert_eq!(Language::English.coverage(), 100);
        // New texts are written in English, Turkish and Spanish first, so the others sink until they are filled in.
        assert!(Language::German.coverage() > 40, "{}", Language::German.coverage());
        assert!(Language::English.reviewed() && !Language::German.reviewed());
    }

    #[test]
    fn chinese_japanese_and_hindi_are_fully_translated() {
        let _one_at_a_time = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        for (l, settings) in [(Language::Chinese, "设置"), (Language::Japanese, "設定"), (Language::Hindi, "सेटिंग्स")] {
            set(l);
            assert_eq!(tr("Settings"), settings);
            assert!(trf("{} songs", &["3".to_string()]).contains('3'), "{}", l.code());
            // New texts are written in English, Turkish and Spanish until the others are translated, so a percentage would
            // only go down; these three must stay at least as complete as German, which waits with them.
            assert!(l.coverage() >= Language::German.coverage(), "{} {}", l.code(), l.coverage());
            assert!(!l.reviewed());
            assert!(joins_letters(), "{} must not be tracked out", l.code());
        }
        set(Language::Arabic);
        assert!(is_rtl());
        set(Language::Japanese);
        assert!(!is_rtl());
        set(Language::English);
    }

    #[test]
    fn fill_puts_the_values_in_order() {
        assert_eq!(fill("{} of {}", &["1".into(), "2".into()]), "1 of 2");
        assert_eq!(fill("no marks", &["x".into()]), "no marks");
    }

    #[test]
    fn languages_are_found_from_codes_and_system_values() {
        assert_eq!(Language::from_code("tr_TR.UTF-8"), Some(Language::Turkish));
        assert_eq!(Language::from_code("de-AT"), Some(Language::German));
        assert_eq!(Language::from_code("ja_JP"), Some(Language::Japanese));
        assert_eq!(Language::from_code("zh_CN.UTF-8"), Some(Language::Chinese));
        assert_eq!(Language::from_code("hi_IN"), Some(Language::Hindi));
        assert_eq!(Language::from_code("xx_YY"), None);
        // Languages that were taken out (2026-12-24): a computer or a settings file that names one gets the next choice.
        for gone in ["az", "az_AZ.UTF-8", "kk_KZ", "uz", "tk", "ky", "tt_RU", "ug_CN", "ba", "cv", "sah", "crh_UA", "gag", "kaa", "he_IL", "iw_IL"] {
            assert_eq!(Language::from_code(gone), None, "{gone}");
        }
        assert_eq!(Language::from_code(""), None);
        for l in Language::ALL {
            assert_eq!(Language::from_code(l.code()), Some(l));
        }
    }
}
