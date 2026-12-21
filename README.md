<p align="center"><img src="docs/images/nexus-banner.svg" alt="Warframe Nexus — твой Warframe-компаньон" width="100%"></p>

<p align="center">
  <a href="https://github.com/AEFSepha/WarframeNexus/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/AEFSepha/WarframeNexus?color=e7c887&label=download"></a>
  <img alt="Windows 10 / 11 x64" src="https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-303a48">
  <img alt="Rust + GPUI" src="https://img.shields.io/badge/Rust-GPUI-e7c887">
  <a href="LICENSE"><img alt="MIT" src="https://img.shields.io/badge/license-MIT-303a48"></a>
</p>

**Нативный помощник Warframe для Windows на Rust.** Энциклопедия, билды, реликвии, Market и твоя коллекция — в одном приложении с интерфейсом Nexus Glass. Русский и английский поиск, локальная SQLite-база и сохранённые данные без сети.

<p align="center"><a href="https://github.com/AEFSepha/WarframeNexus/releases/latest"><b>Скачать для Windows</b></a> · <a href="https://github.com/AEFSepha/WarframeNexus/issues">Сообщить об ошибке</a> · <a href="CHANGELOG.md">Изменения</a></p>

## Установка

1. Открой [последний релиз](https://github.com/AEFSepha/WarframeNexus/releases/latest) и скачай `WarframeNexus-ВЕРСИЯ-Setup-x64.exe`.
2. Запусти установщик Nexus и выбери папку. Rust, Build Tools и отдельная установка Visual C++ Runtime не нужны.
3. Открой приложение. Начальный каталог включён в пакет; цены, состояние мира и новые изображения загружаются из сети.

Windows 10 build 19041 / Windows 11, x64, Direct3D 11. Установщик и окно удаления оформлены в стиле Nexus без стандартной рамки Windows. Это **preview**: бинарники пока без цифровой подписи, проверка на чистой VM и отдельном ПК ещё впереди.

## Возможности

| Раздел | Что умеет |
| --- | --- |
| **Библиотека** | Реальный каталог WFCD, поиск RU/EN, сетка и список, вкладки предмета, добыча и шансы, сравнение, избранное и недавние просмотры. |
| **Конструктор билдов** | Раскладка модов с раскрытием при наведении, перетаскивание, ранги, полярности, вместимость и Формы; Riven, мистификаторы, осколки Архонта и способности Гельминта в поддержанных расчётах. |
| **Билды сообщества** | Отдельный поиск, фильтры, сортировка от новых к старым, просмотр состава внутри приложения и редактирование локальной копии. |
| **Реликвии** | Своя реликвия и улучшение для каждого игрока, смешанные отряды до четырёх участников, вероятность цели, EV наград по котировкам Market и полезность для коллекции. |
| **Market и состояние мира** | Публичные ордера, фильтры платформы/статуса/ранга, статистика цен, циклы, разломы, Баро, вылазки, архонты и другие события PC. |
| **Коллекция и планировщик** | Запасы, цели, рецепты и резервы, ручной учёт мастерства, виртуальная кузница, импорт/экспорт профиля. |
| **Настройки** | Пять тем, компактная навигация, Performance, полный экран, боковые кнопки мыши, проверка обновлений и установка с сохранением данных. |

Расчёт билдов не покрывает все механики игры: неподдержанные эффекты отмечаются в результатах. Цены Market относятся к выставленным ордерам и не гарантируют продажу. [Все ограничения](KNOWN_ISSUES.md).

## Обновления и твои данные

В **Настройках → Обновления приложения** подключён `AEFSepha/WarframeNexus`. Nexus проверяет стабильные GitHub Releases; установка запускается только по твоей команде. Перед обновлением сохраняются настройки и открытый билд, создаётся согласованная резервная копия базы.

Коллекция, билды, избранное и настройки хранятся локально в `data` рядом с приложением. При обновлении они сохраняются. При удалении можно оставить данные или стереть их полностью с отдельным подтверждением. Папку можно переопределить через `NEXUS_DATA_DIR`.

Для обновления **из файла** скачай EXE и `SHA256SUMS.txt` из одного релиза в одну папку. [Подробности обновлений](docs/app-updates.md) · [Установщик и удаление](docs/installer.md).

## Разработка

Нужны Rust Stable MSVC и Microsoft C++ Build Tools с Windows SDK. Для сборки установщика также нужны Python + Pillow, Inno Setup 7 и VC143 x64 Redistributable из Build Tools.

```powershell
.\scripts\dev.ps1 run
.\scripts\dev.ps1 check
.\scripts\dev.ps1 test
.\scripts\dev.ps1 fmt
.\scripts\dev.ps1 clippy
.\scripts\dev.ps1 release
```

Скрипты используют обычный Cargo из PATH; локальная установка в `.tools` поддерживается автоматически. [Как участвовать](CONTRIBUTING.md) · [Автосборки и релизы](docs/releasing.md).

| Путь | Назначение |
| --- | --- |
| `apps/nexus-desktop` | Окно приложения и интерфейс GPUI. |
| `apps/nexus-installer` | Установщик, обновление и удаление на Rust/Win32. |
| `crates/nexus-domain` | Расчёты и предметная модель. |
| `crates/nexus-database` | SQLite, миграции и локальные данные. |
| `crates/nexus-data-sync` | Источники данных, HTTP и кеши. |
| `crates/nexus-glass` | Компоненты интерфейса и темы. |

## Документация

[Архитектура](ARCHITECTURE.md) · [ТЗ](docs/SPECIFICATION.md) · [Статус разработки](PROGRESS.md) · [Редактор билдов](docs/build-editor.md) · [Реликвии и экономика](docs/relic-economy.md) · [Проверки Windows](docs/windows-validation.md).

## Источники и лицензия

Каталог и переводы — [WFCD](https://github.com/WFCD/warframe-items), состояние мира — [WarframeStat](https://api.warframestat.us/), цены — [warframe.market](https://warframe.market/), публичные билды — Arsenyx, добыча — таблицы DE и зеркало WFCD. [Подробности и атрибуция](docs/data-sources.md), [лицензии зависимостей](licenses/THIRD-PARTY-NOTICES.md).

Визуальный референс — [Glass Dock](https://github.com/Nixouuu/glass-dock); его код и изображения не включены. Эмблема и интерфейс Nexus реализованы в этом проекте.

Код проекта распространяется по [MIT](LICENSE). Warframe и игровые материалы принадлежат Digital Extremes. **Это независимый проект сообщества, не официальный клиент Warframe.**
