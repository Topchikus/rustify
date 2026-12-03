# Rustify

![logo](docs/assets/logo.png)

**[English](#english) · [Русский](#русский)**

---

<a id="english"></a>

## Rustify (English)

A lightweight native Spotify desktop client written in **Rust** (`iced 0.13` + WGPU + native audio playback via Spotify Soloist + DJ Mix Mode + Discord Rich Presence with live lyrics) with full **English** and **Russian** UI localization.

**Why Rustify?** This program was built to improve performance and keep Spotify genuinely lightweight — **a music player should give you music, not bog down your computer.** Instead of shipping heavy Chromium/Electron multi-process overhead, Rustify runs as a single fast native binary.

> Unofficial client; not affiliated with Spotify. All trademarks and media belong to their respective owners.

### Performance: Before & After

| Client | Processes | CPU | RAM | Disk |
| --- | --- | --- | --- | --- |
| **Official Spotify (Before)** | 7 processes (`Spotify (7)`) | `7.1%` | `774.0 MB` | `0.2 MB/s` |
| **Rustify (After)** | 1 native process (`rustify.exe`) | `0.3%` | `201.5 MB` | `0 MB/s` |

**Before (Official Spotify):**

![Official Spotify Task Manager usage](docs/screenshots/before-spotify-taskmgr.png)

**After (Rustify):**

![Rustify Task Manager usage](docs/screenshots/after-rustify-taskmgr.png)

### Screenshots

**Home, Made For You & Now Playing**
![Rustify Home View](docs/screenshots/app-home.jpg)

**DJ Mix Mode, Camelot Key Matching & Transition Editor**
![Rustify DJ Mix Mode](docs/screenshots/app-dj-mix.jpg)

**Synchronized Live Lyrics**
![Rustify Live Lyrics](docs/screenshots/app-lyrics.jpg)

### Key Features

- **Native Rust UI (`iced` + WGPU MSAA):** fast frameless Spotify Desktop-inspired interface, smooth animations, and 3D cover parallax in Lightbox.
- **3-Step Setup Wizard + Language Switcher (`EN` / `RU`):** guided onboarding right on the login screen:
  1. Connect your **Spotify Client ID** (one-click copy for Redirect URI `rustify://callback`).
  2. Sign in via system browser using **OAuth PKCE** (`rustify://callback`).
  3. Configure native **Soloist API Key** audio playback, optional local proxy, and **Discord RPC**.
- **Home, Made For You, Top Tracks 2026 & Recommended Stations:** personalized Daily Mixes, Wrapped / Top Tracks 2026, stations based on your artists and tracks, server-backed collections, and podcasts.
- **Search Playlists (`Spotify Embed` fallback):** loads exact tracklists for third-party public playlists even under 2026 Development Mode restrictions (`403` on `/tracks`).
- **DJ Mix Mode & DSP Engine (`mix_dsp.rs`):** Camelot Wheel and BPM beatmatching, transition visualizer (`TransitionWaveCanvas`), filters, EQ, and echo — available on **mixes, playlists, artist pages, and albums**.
- **Synchronized Lyrics & Music Videos:** line-by-line and word-by-word karaoke highlighting, sync offset calibration, and video mode.
- **Built-in Discord Rich Presence (`discord_rpc.rs`):** auto-connects to desktop Discord via Named Pipe (`\\.\pipe\discord-ipc-0..9`), displaying album cover art, live lyric lines (`♪ ...`), playback progress, and a **Download Rustify** GitHub link button.
- **Windows SMTC Media Keys (`media_keys.rs`).**

### Quick Start (Windows)

#### Prebuilt Release
1. Download `rustify-v0.1.0-windows-x64.zip` from **Releases** and extract `rustify.exe`.
2. On first launch, choose **English** or **Русский** at the top of the setup screen and follow the **3-step Setup Wizard**:
   - In the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard) *(Spotify requires an active Premium subscription to create a Dev app)*, create an app with Redirect URI `rustify://callback` and **Web API** checked.
   - Paste your **Client ID** in Step 1, then click **Log in with Spotify** in Step 2.
   - In Step 3, optionally add your **Soloist API Key** (for direct in-app audio playback) and a local proxy (if you are not using a system VPN).

> **Discord RPC note:** run Discord without Administrator privileges (or run `rustify.exe` as Administrator as well), otherwise Windows blocks access to `\\.\pipe\discord-ipc-0`.  
> All settings and tokens are stored strictly locally in `%APPDATA%\rustify\config.json` and are never included in the repository.

#### Build from Source
Requires **Rust** (`stable`, MSVC toolchain on Windows):

```powershell
cargo test --release --locked
cargo build --release --locked
```

Built binary: `target\release\rustify.exe`.

### License
[MIT](LICENSE)

---

<a id="русский"></a>

## Rustify (Русский)

Лёгкий нативный десктопный клиент для Spotify на **Rust** (`iced 0.13` + WGPU + нативный звук через Spotify Soloist + DJ Mix Mode + Discord Rich Presence с живыми текстами песен) с полной поддержкой **Русского** и **English** интерфейса.

**Зачем создан Rustify?** Данная программа создана в целях улучшения производительности и лёгкости Spotify — **ведь программа должна давать музыку, а не нагружать компьютер.** Вместо тяжёлых фоновых процессов Chromium/Electron клиент работает как один быстрый нативный процесс.

> Неофициальный клиент; проект не аффилирован со Spotify. Товарные знаки и медиаданные принадлежат их правообладателям.

### Производительность: До и После

| Клиент | Процессы | ЦП (CPU) | Память (RAM) | Диск |
| --- | --- | --- | --- | --- |
| **Официальный Spotify (До)** | 7 процессов (`Spotify (7)`) | `7,1%` | `774,0 МБ` | `0,2 МБ/с` |
| **Rustify (После)** | 1 нативный процесс (`rustify.exe`) | `0,3%` | `201,5 МБ` | `0 МБ/с` |

**До (официальный Spotify):**

![Нагрузка официального Spotify в Диспетчере задач](docs/screenshots/before-spotify-taskmgr.png)

**После (Rustify):**

![Нагрузка Rustify в Диспетчере задач](docs/screenshots/after-rustify-taskmgr.png)

### Скриншоты интерфейса

**Главная, подборки «Только для тебя» и панель «Сейчас играет»**
![Главный экран Rustify](docs/screenshots/app-home.jpg)

**DJ Mix Mode, подбор по Camelot / BPM и редактор переходов**
![DJ Mix Mode в Rustify](docs/screenshots/app-dj-mix.jpg)

**Синхронизированный текст песен**
![Текст песен в Rustify](docs/screenshots/app-lyrics.jpg)

### Основные возможности

- **Нативный Rust UI (`iced` + WGPU MSAA):** быстрый фреймлесс-интерфейс в стиле Spotify Desktop, плавные 60fps-анимации и 3D-параллакс обложек в Lightbox.
- **Пошаговая настройка (3 шага) + выбор языка (`RU` / `EN`):** встроенный мастер настройки прямо на экране входа:
  1. Подключение вашего **Spotify Client ID** (Redirect URI: `rustify://callback`) с кнопкой копирования в 1 клик.
  2. Вход через системный браузер по **OAuth PKCE** (`rustify://callback`).
  3. Настройка нативного звука **Soloist API Key**, опционального прокси и статуса **Discord RPC**.
- **Главная, «Только для тебя», «Топ-треки 2026» и «Рекомендуемые станции»:** персональные миксы дня, Итоги 2026, радиостанции по вашим артистам/трекам, подборки с серверов Spotify и подкасты.
- **Плейлисты из поиска (`Spotify Embed` фолбэк):** точная загрузка треклистов сторонних публичных плейлистов даже при ограничениях 2026 Development Mode (`403` на `/tracks`).
- **DJ Mix Mode & DSP-движок (`mix_dsp.rs`):** сведение по Camelot Wheel и BPM, визуализация переходов (`TransitionWaveCanvas`), фильтры, эквализация и эхо — доступно **для миксов, плейлистов, страниц артистов и альбомов**.
- **Синхронизированный текст и клипы:** построчная и пословная подсветка караоке, компенсация задержки и видеорежим.
- **Встроенный Discord Rich Presence (`discord_rpc.rs`):** автоматическое подключение к десктопному Discord через Named Pipe (`\\.\pipe\discord-ipc-0..9`), отображение обложки, текущей строки текста песни (`♪ ...`), полосы воспроизведения и кнопки **Download Rustify** со ссылкой на GitHub.
- **Медиа-клавиши Windows SMTC (`media_keys.rs`).**

### Быстрый старт (Windows)

#### Готовая сборка
1. Скачайте `rustify-v0.1.0-windows-x64.zip` из раздела **Releases** и распакуйте `rustify.exe`.
2. При первом запуске выберите язык (**Русский** / **English**) и пройдите **3 шага настройки**:
   - В [Spotify Developer Dashboard](https://developer.spotify.com/dashboard) *(Spotify требует активную подписку Premium для создания Dev-приложения)* создайте app с Redirect URI `rustify://callback` и отмеченным `Web API`.
   - Вставьте **Client ID** на Шаге 1, затем нажмите **Войти через Spotify** на Шаге 2.
   - На Шаге 3 при желании укажите **Soloist API Key** (для воспроизведения звука прямо внутри Rustify) и локальный прокси (если не используете системный VPN).

> **Примечание по Discord RPC:** запускайте Discord без прав администратора (либо запускайте `rustify.exe` тоже от администратора), иначе Windows заблокирует доступ к `\\.\pipe\discord-ipc-0`.  
> Все ваши настройки и токены хранятся только локально в `%APPDATA%\rustify\config.json` и не попадают в репозиторий.

#### Сборка из исходников
Требуется установленный **Rust** (`stable`, MSVC toolchain на Windows):

```powershell
cargo test --release --locked
cargo build --release --locked
```

Готовый файл: `target\release\rustify.exe`.

### Лицензия
[MIT](LICENSE)
