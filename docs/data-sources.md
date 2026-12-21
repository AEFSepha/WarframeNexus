# Источники данных — исследование 16 декабря 2026

Машинный отчёт: [source-probe.json](source-probe.json). Это снимок доступности и базовой структуры ответов, а не гарантия всех контрактов API.

| Источник | Наблюдение | Следующий шаг |
|---|---|---|
| [Glass Dock](https://github.com/Nixouuu/glass-dock) | В архиве README, SECURITY, изображения; исходников и LICENSE нет; `/LICENSE` возвращает 404 | Собственная реализация визуальных принципов; не включать чужие изображения в сборку |
| [WFCD warframe-items](https://github.com/WFCD/warframe-items) | LICENSE доступна, MIT; Warframes.json — массив с uniqueName и components | Зафиксировать схему, i18n RU и отдельный Components catalog; уточнить права на игровые тексты/изображения |
| [Worldstate](https://api.warframestat.us/pc) | HTTP 200, timestamp, fissures и циклы присутствуют | Адаптер с таймаутами, кешем, проверкой expiry и поддержкой сна ОС |
| [Market v2](https://api.warframe.market/v2/items) | HTTP 200, envelope apiVersion/data/error, data — массив | Проверить [документацию](https://docs.warframe.market/), лимиты, ордера, заголовки платформы/языка и условия использования |
| [Официальные таблицы](https://www.warframe.com/droptables) | HTTP 200 после редиректа на CDN, HTML | Парсер с сохранёнными fixtures и проверкой структуры; не считать HTML стабильным API |
| [Wiki API](https://wiki.warframe.com/api.php?action=query&meta=siteinfo&format=json) | `/api.php` — HTTP 200, siteinfo/query/general, MediaWiki 1.45.9; прежний кандидат `/w/api.php` — 404 | Проверить условия доступа, лицензию текстов и API etiquette перед интеграцией |

Разрешение на копирование кода/ассетов Glass Dock не установлено. Чужие бинарные релизы не скачивались и не запускались.

Релиз не должен поставлять фиктивные данные при недоступности источника. Показывать время последней успешной синхронизации, устаревание кеша и конкретную ошибку. Для 429 соблюдать Retry-After; для временных сбоев — ограниченный exponential backoff; каждый источник получает независимый лимитер.

## Интегрировано в Nexus Core

Используются 20 отдельных JSON-категорий из `WFCD/warframe-items/data/json` и `i18n/ru.json`. `All.json` в проверенном источнике возвращает 404 и не используется. При живой проверке сохранено 10 755 уникальных записей; это число меняется вместе с источником. Компоненты связаны через uniqueName, полные исходные поля сохраняются в SQLite JSON. Изображения загружаются по imageName из `WFCD/warframe-items/data/img` через jsDelivr, с резервным `cdn.warframestat.us/img/`, и кешируются локально. Резервный CDN в проверке 20 декабря отвечал 403 на legacy-имена; jsDelivr вернул реальный PNG реликвии. Для Market используются thumb/icon из его каталога. Картинки наград Worldstate разрешаются через точные uniqueName либо thumbnail источника.

`drops[].chance` и `rewards[].chance` в этом источнике уже выражены в процентах. `criticalChance` и `procChance` оружия — доли единицы. В интерфейсе эти величины форматируются по разным правилам.

Тексты и значения отображаются с атрибуцией WFCD; MIT-файл источника сохранён в `licenses/WFCD-MIT.txt`. Игровые изображения не включаются в исходный дистрибутив и загружаются в пользовательский кеш. Права на Warframe принадлежат Digital Extremes.

## Интеграция публичных сервисов — 17 декабря 2026

Market v2 и Worldstate PC теперь подключены к приложению. Изучены официальные контракты Market: [overview](https://docs.warframe.market/docs/api/overview/), [manifests](https://docs.warframe.market/docs/api/manifests/), [orders](https://docs.warframe.market/docs/api/orders/). Реальные ответы проверены CLI и живым интерфейсом; кеши и связи сохраняются в SQLite. Реальные реликвии WFCD связаны с калькулятором по uniqueName и вариантам улучшения. Технические подробности, ограничения и команды проверки — [live-core.md](live-core.md). Таблица выше сохраняет исторические результаты первоначального исследования.


## Добыча и экран улучшений — 17 декабря 2026

Подключено машиночитаемое зеркало официальных таблиц DE из WFCD/warframe-drop-data. Компоновка улучшений сверена с официальными игровыми скриншотами. Источники, расчёт шансов, кеш и ограничения описаны в [upgrade-and-acquisition.md](upgrade-and-acquisition.md).
