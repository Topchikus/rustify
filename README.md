# Rustify

Лёгкий нативный десктопный клиент для Spotify на **Rust** (`iced 0.13` + WGPU + нативный звук через Spotify Soloist + DJ Mix Mode + Discord Rich Presence с живыми текстами песен) с полной поддержкой **Русского** и **English** интерфейса.

> Неофициальный клиент; проект не аффилирован со Spotify. Товарные знаки и медиаданные принадлежат их правообладателям.

---

## Основные возможности

- **Нативный Rust UI (`iced` + WGPU MSAA):** быстрый фреймлесс-интерфейс в стиле Spotify Desktop, плавные 60fps-анимации и 3D-параллакс обложек в Lightbox.
- **Пошаговая настройка (3 шага) + выбор языка (`RU` / `EN`):** встроенный мастер настройки прямо на экране входа:
  1. Подключение вашего **Spotify Client ID** (Redirect URI: `rustify://callback`) с кнопкой копирования в 1 клик.
  2. Вход через системный браузер по **OAuth PKCE** (`rustify://callback`).
  3. Настройка нативного звука **Soloist API Key**, опционального прокси и статуса **Discord RPC**.
- **Главная, «Только для тебя», «Топ-треки 2026» и «Рекомендуемые станции»:** персональные миксы дня, Итоги 2026, радиостанции по вашим артистам/трекам, подборки с серверов Spotify и подкасты.
- **Плейлисты из поиска (`Spotify Embed` фолбэк):** точная загрузка треклистов сторонних публичных плейлистов даже при ограничениях 2026 Development Mode (`403` на `/tracks`).
- **DJ Mix Mode & DSP-движок (`mix_dsp.rs`):** сведение по Camelot Wheel и BPM, визуализация переходов (`TransitionWaveCanvas`), фильтры, эквализация и эхо — доступно **для миксов, плейлистов, страниц артистов и альбомов**.
- **Синхронизированный текст и клипы:** построчная и пословная подсветка караоке, компенсация задержки и видеорежим.
- **Встроенный Discord Rich Presence (`discord_rpc.rs`):** автоматическое подключение к десктопному Discord через Named Pipe (`\\.\pipe\discord-ipc-0..9`), отображение обложки, текущей строки текста песни (`♪ ...`) и кнопки **Rustify** со ссылкой на GitHub.
- **Медиа-клавиши Windows SMTC (`media_keys.rs`).**

---

## Быстрый старт (Windows)

### Готовая сборка
1. Скачайте `rustify-v0.1.0-windows-x64.zip` из раздела **Releases** и распакуйте `rustify.exe`.
2. При первом запуске выберите язык (**Русский** / **English**) и пройдите **3 шага настройки**:
   - В [Spotify Developer Dashboard](https://developer.spotify.com/dashboard) *(Spotify требует активную подписку Premium для создания Dev-приложения)* создайте app с Redirect URI `rustify://callback` и отмеченным `Web API`.
   - Вставьте **Client ID** на Шаге 1, затем нажмите **Войти через Spotify** на Шаге 2.
   - На Шаге 3 при желании укажите **Soloist API Key** (для воспроизведения звука прямо внутри Rustify) и локальный прокси (если не используете системный VPN).

> **Примечание по Discord RPC:** запускайте Discord без прав администратора (либо запускайте `rustify.exe` тоже от администратора), иначе Windows заблокирует доступ к `\\.\pipe\discord-ipc-0`.  
> Все ваши настройки и токены хранятся только локально в `%APPDATA%\rustify\config.json` и не попадают в репозиторий.

### Сборка из исходников
Требуется установленный **Rust** (`stable`, MSVC toolchain на Windows):

```powershell
cargo test --release --locked
cargo build --release --locked
```

Готовый файл: `target\release\rustify.exe`.

---

## English Quick Start

1. Download `rustify-v0.1.0-windows-x64.zip` from **Releases** and run `rustify.exe`.
2. Pick **English** or **Русский** at the top of the setup screen and follow the built-in **3-step Setup Wizard**:
   - **Step 1:** Create an app in Spotify Developer Dashboard (requires Spotify Premium) with Redirect URI `rustify://callback` and `Web API` checked, then paste your **Client ID**.
   - **Step 2:** Click **Log in with Spotify** and accept the browser prompt to return to Rustify.
   - **Step 3:** Optionally add your **Soloist API Key** (native in-app audio) and proxy (if not using a system VPN).
3. If Discord is running **As Administrator**, uncheck *Run as administrator* on Discord (or run Rustify as Admin) so Rich Presence can connect to `\\.\pipe\discord-ipc-0`.

## License
[MIT](LICENSE)
