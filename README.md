# MacShell для Windows

Оболочка в стиле macOS Tahoe для Windows 10/11: строка меню, Dock, Пункт управления, Spotlight, виджеты,
экран блокировки и настройки. Написана на Rust поверх Win32, Direct2D и DirectComposition, без браузерного движка.

По мотивам [MacShell для Hyprland](https://github.com/0-ss/MacShell) (© 2026 Rickky, MIT). Код свой: оригинал
написан на QML и работает только в Linux. Из него взят шрифт часов Open Runde.

![Экран блокировки](docs/lock.png)

| Виджеты | Spotlight и Dock |
|---|---|
| ![Виджеты](docs/widgets.png) | ![Spotlight](docs/spotlight.png)<br>![Dock](docs/dock.png) |

## Скачать

Готовый `macshell.exe` лежит в [Releases](https://github.com/xayperx2/macshell-win/releases/latest). Установка не нужна.
Файл без цифровой подписи, поэтому SmartScreen может предупредить: «Подробнее» → «Выполнить в любом случае».

## Сборка и команды

Нужны Windows 10/11 и [Rust](https://rustup.rs) с инструментами MSVC.

    cargo build --release
    target\release\macshell.exe

| Команда | Что делает |
|---|---|
| `macshell.exe` | запуск; если уже запущена, открывает настройки |
| `macshell.exe cc`, `spot`, `notes`, `lock` | открыть панель |
| `macshell.exe settings 6` | открыть страницу настроек |
| `macshell.exe quit` | выйти и вернуть панель задач |
| `macshell.exe --restore` | только вернуть панель задач |

Клавиши: Spotlight — Alt+Пробел (если занято, Ctrl+Alt+Пробел), экран блокировки — Ctrl+Alt+L.
Правая кнопка мыши: на Dock и на строке меню — меню, на виджете — настройки. Виджеты можно перетаскивать.

## Почему это легко для слабого ПК

- «Жидкое стекло» считается один раз при открытии панели и хранится картинкой. Шейдеров нет.
- Открытие и закрытие панелей анимирует сама Windows (DWM).
- Пока ничего не меняется, ничего не рисуется. Поверх полноэкранной игры строка меню и Dock скрыты.
- «Лёгкий режим» убирает увеличение Dock и анимации; сам включается при 2 ядрах, 4 ГБ памяти или без видеокарты.

## Ограничения

- Экран блокировки — заставка, а не защита. По-настоящему блокирует кнопка «Заблокировать Windows».
- Только основной монитор.
- Стекло панелей преломляет снимок экрана, сделанный при открытии; у Dock и виджетов — обои.
- В сеть уходят: IP-адрес для города (ip-api.com, если город не указан), координаты (Open-Meteo),
  название песни и исполнитель (LRCLIB).

## Файлы

`src/main.rs` цикл и действия · `gfx.rs` рисование · `glass.rs` стекло · `panels.rs` строка меню и панели ·
`dock.rs` · `spot.rs` · `widgets.rs` · `lock.rs` · `prefs.rs` настройки · `bg.rs` музыка, звук, погода, тексты ·
`sys.rs` Windows. Настройки: `%APPDATA%\MacShell\settings.json`.

## Лицензия

[MIT](LICENSE). Лицензия исходного MacShell: [assets/LICENSE-MacShell.txt](assets/LICENSE-MacShell.txt).
