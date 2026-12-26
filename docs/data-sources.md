# Источники данных — исследование 16 декабря 2026

Машинный отчёт: [source-probe.json](source-probe.json). Это снимок доступности и базовой структуры ответов, а не гарантия всех контрактов API.

| Источник | Наблюдение | Следующий шаг |
|---|---|---|
| [WFCD warframe-items](https://github.com/WFCD/warframe-items) | LICENSE доступна, MIT; Warframes.json — массив с uniqueName и components | Зафиксировать схему, i18n RU и отдельный Components catalog; уточнить права на игровые тексты/изображения |
| [Worldstate](https://api.warframestat.us/pc) | HTTP 200, timestamp, fissures и циклы присутствуют | Адаптер с таймаутами, кешем, проверкой expiry и поддержкой сна ОС |
| [Market v2](https://api.warframe.market/v2/items) | HTTP 200, envelope apiVersion/data/error, data — массив | Проверить [документацию](https://docs.warframe.market/), лимиты, ордера, заголовки платформы/языка и условия использования |
| [Официальные таблицы](https://www.warframe.com/droptables) | HTTP 200 после редиректа на CDN, HTML | Парсер с сохранёнными fixtures и проверкой структуры; не считать HTML стабильным API |
| [Wiki API](https://wiki.warframe.com/api.php?action=query&meta=siteinfo&format=json) | `/api.php` — HTTP 200, siteinfo/query/general, MediaWiki 1.45.9; прежний кандидат `/w/api.php` — 404 | Проверить условия доступа, лицензию текстов и API etiquette перед интеграцией |


Релиз не должен поставлять фиктивные данные при недоступности источника. Показывать время последней успешной синхронизации, устаревание кеша и конкретную ошибку. Для 429 соблюдать Retry-After; для временных сбоев — ограниченный exponential backoff; каждый источник получает независимый лимитер.

## Интегрировано в Nexus Core

Используются 20 отдельных JSON-категорий из `WFCD/warframe-items/data/json` и `i18n/ru.json`. `All.json` в проверенном источнике возвращает 404 и не используется. При живой проверке сохранено 10 755 уникальных записей; это число меняется вместе с источником. Компоненты связаны через uniqueName, полные исходные поля сохраняются в SQLite JSON. Изображения загружаются по imageName из `WFCD/warframe-items/data/img` через jsDelivr, с резервным `cdn.warframestat.us/img/`, и кешируются локально. Резервный CDN в проверке 20 декабря отвечал 403 на legacy-имена; jsDelivr вернул реальный PNG реликвии. Для Market используются thumb/icon из его каталога. Картинки наград Worldstate разрешаются через точные uniqueName либо thumbnail источника.

`drops[].chance` и `rewards[].chance` в этом источнике уже выражены в процентах. `criticalChance` и `procChance` оружия — доли единицы. В интерфейсе эти величины форматируются по разным правилам.

Тексты и значения отображаются с атрибуцией WFCD; MIT-файл источника сохранён в `licenses/WFCD-MIT.txt`. Игровые изображения не включаются в исходный дистрибутив и загружаются в пользовательский кеш. Права на Warframe принадлежат Digital Extremes.

## Интеграция публичных сервисов — 17 декабря 2026

Market v2 и Worldstate PC теперь подключены к приложению. Изучены официальные контракты Market: [overview](https://docs.warframe.market/docs/api/overview/), [manifests](https://docs.warframe.market/docs/api/manifests/), [orders](https://docs.warframe.market/docs/api/orders/). Реальные ответы проверены CLI и живым интерфейсом; кеши и связи сохраняются в SQLite. Реальные реликвии WFCD связаны с калькулятором по uniqueName и вариантам улучшения. Технические подробности, ограничения и команды проверки — [live-core.md](live-core.md). Таблица выше сохраняет исторические результаты первоначального исследования.


## Добыча и экран улучшений — 17 декабря 2026

Подключено машиночитаемое зеркало официальных таблиц DE из WFCD/warframe-drop-data. Компоновка улучшений сверена с официальными игровыми скриншотами. Источники, расчёт шансов, кеш и ограничения описаны в [upgrade-and-acquisition.md](upgrade-and-acquisition.md).

### Иконки и локализация способностей Гельминта

Имена, идентификаторы источника и имена PNG сопоставлены по `Warframes.json` и `i18n/ru.json` из [WFCD/warframe-items](https://github.com/WFCD/warframe-items), срез каталога от 23 декабря 2026 года. Для собственных способностей используется запись Helminth. Карточка публичного билда сперва разрешает игровой `uniqueName`, затем известное имя, чтобы не подменить одноимённые способности. 43 поддерживаемых в редакторе PNG проверены по сигнатуре и размеру в открытом CDN. Файлы запрашиваются через обычный кеш WFCD (jsDelivr с резервом WarframeStat), не включены в исходный дистрибутив и принадлежат Digital Extremes. Русские и английские краткие пояснения эффектов составлены отдельно от исходных числовых значений. Неизвестный текст публичного источника отмечается как EN, а не заменяется вымышленным эффектом; числовые параметры остаются такими, как переданы источником.

### Проверка отсутствующих изображений — 23 декабря 2026

Сверены 10 755 активных записей каталога и дерево WFCD/warframe-items (sha a4ee6215fd471469ecf33df14d62a720bea37d61). Все 4 171 различное указанное имя файла есть в `data/img`. У 281 узла карты нет отдельного предметного изображения; 18 записей предметов не имели имени файла, ещё одна имела апостроф в корректном имени. Строгие соответствия для наград StoreItems проверены по `uniqueName` и официальному [PublicExport](https://origin.warframe.com/PublicExport/index_en.txt.lzma), включая конкретные текстуры трёхдневных усилителей. Иконка легендарного ядра — точная карточка `legendary_fusion_core` Warframe Market; для записи системы Гельминта используется значок её игрового испытания, не портрет заменяемого варфрейма. Изображения остаются собственностью Digital Extremes и загружаются по мере просмотра. Добавлено резервное зеркало raw.githubusercontent.com для тех же файлов WFCD и проверка декодирования; ошибочные HTML/повреждённые изображения не считаются кэшем. Изображения не скачиваются массово при запуске.


### Резервный источник циклов локаций

- Основной источник полного Worldstate: [WarframeStat.us](https://api.warframestat.us/pc). Разломы, задания, награды, новости и прочие карты остаются данными основного источника.
- Если конкретный цикл отсутствует, истёк или первичный снимок устарел уже при получении, используется публичный [Worldstate Digital Extremes](https://api.warframe.com/cdn/worldState.php). Это отдельный снимок для циклов Земли, Цетуса, Долины Сфер, Камбиона, Заримана и Дувири, ротации Варзии и подтверждённых полей событий; он не заменяет полный Worldstate. Кэш `world:cycles:de` не смешивается с русским/английским кэшами основного источника.
- Состояния/переходы рассчитываются по UTC и проверенным правилам [WFCD warframe-worldstate-parser](https://github.com/WFCD/warframe-worldstate-parser/tree/master/lib/models) (MIT, уведомление об авторстве и лицензии в `world_cycles.rs`). Цетус/Камбион/Зариман используют реальную границу наград CetusSyndicate; без действительной границы эти циклы не выдумываются. Учитывается реальное `Time` источника, запрос ограничен 8 секундами. Интерфейс обозначает расчёт и возраст снимка, а невозможность загрузки сообщается отдельно. Обновление каждые 10 минут, при известной границе цикла возможно досрочное обновление с ограничением повторов.
- [GameTimerPro](https://www.gametimerpro.com/warframe-timers/) доступен кнопкой внешнего сайта. Данные страницы не сканируются приложением: нет документированного API с разрешением на распространение, [условия использования](https://www.gametimerpro.com/terms-of-use/) ограничивают копирование/распространение. При проверке страница содержала нулевой timestamp Дувири и не раскрывала происхождение/время своего снимка. Не отключается проверка TLS и не используется сторонний прокси.

### 0.7.0: прямые события DE при недоступности WarframeStat

- Используется тот же официальный ограниченный по времени и размеру запрос `worldState.php`, без новой сетевой петли. Данные разломов (ActiveMissions и VoidStorms), вторжений, оповещений, вылазок/Архонтских охот, Ночной волны, Баро и официальных новостей преобразуются только из действительных полей. Частичные данные и возраст обозначаются. Арбитраж не угадывается из списка синдикатных миссий.
- Схема и формула вторжения сверены с [WFCD parser](https://github.com/WFCD/warframe-worldstate-parser/tree/7ad785254d27332043ad119413b2bfe1d50b4137/lib/models), MIT; точные словари [WFCD data](https://github.com/WFCD/warframe-worldstate-data/tree/80675d208f81e33e1c8360c0d6825ea6ed91dedd/data), MIT, атрибуция встроена в `world_event_labels.json`. Идентификаторы узлов и наград проверяются по локальному каталогу. Репутация Daily/Weekly/Elite 1000/4500/7000 и актуальная цель Bow Offense проверены по [официальной Ночной волне](https://www.warframe.com/en/nightwave) 26 декабря 2026 г.
- Снимок DE хранится в прежнем отдельном ключе `world:cycles:de` с совместимым необязательным полем `world_events`, не перезаписывает кэш WarframeStat. Просроченный кэш не считается свежим. Бонусы Тау, Инкарнона и наборов модов используют проверенные данные [обновления 45](https://www.warframe.com/en/patch-notes/pc/45-0-0), [41](https://www.warframe.com/en/patch-notes/pc/41-0-0) и [38.5](https://www.warframe.com/en/patch-notes/pc/38-5-0); непроверенные механики помечены.

### Official recipe supplement (preview 0.7.0)

- Digital Extremes [ExportRecipes_en](https://content.warframe.com/PublicExport/Manifest/ExportRecipes_en.json!00_pMwi+8-0wKYeOrAXqp72qw), verified 2026-12-26, original SHA-256 `998e6cb0bd1cf5f8e9c1ff9f85292f33483523432b679fc60daee6a97f0b0eff`: 1,913 public recipe records. `official_recipes.json` is the same JSON content compact-serialized (not the same byte hash). Pinned, not live rotation data; no secret ingredients inferred. Regenerate using the current DE index and a reviewed, exact manifest URL; verify count, schema and raw SHA-256 before replacing the bundle.
- Exact output and blueprint IDs remain distinct. The supplement is applied to active WFCD outputs on refresh and once to an existing catalogue on startup, without touching saved inventory identities or changing the WFCD refresh timestamp. Direct drops remain direct; exact blueprint-labeled drop rows move to their blueprint ID. Explicit alternatives are listed rather than merged. Unresolved ingredient IDs remain visible as unavailable.
- Digital Extremes [ExportResources_en](https://content.warframe.com/PublicExport/Manifest/ExportResources_en.json!00_caOBK2DVQxDnYmv-fT2d8Q), verified 2026-12-24: 439 exact records with numeric `primeSellingPrice` preserved separately as `official_resource_prices.json`. A matching official result price is reference metadata only; it is not proof of actual ducat kiosk redemption. Crafted parts are not presented as tradable blueprints. No photos or other game assets were added.
- Initial read-only audit found 480 exact missing single recipes, one Sagek barrel ambiguity and six missing Equinox ingredient identities. Subsequent exact official-data corrections documented below resolved the ambiguity and all six missing IDs; no invented ingredient identity or recipe is used.


### Equinox six missing component identities (26 December 2026)

- Six exact crafted component IDs and descriptions are matched between [DE ExportResources EN](https://content.warframe.com/PublicExport/Manifest/ExportResources_en.json!00_caOBK2DVQxDnYmv-fT2d8Q) SHA-256 `69e35bf95c14f2f2e9a5a2fb3b23604f2965925f540c9528ac066423f7653d87` and [RU](https://content.warframe.com/PublicExport/Manifest/ExportResources_ru.json!00_TyJuDyfss6XspzMZJkopZA) SHA-256 `1344d1c2753068c48aa785fcd7ebeca9f8a8917255969f3cbcbd9ee8872d6fce`. Exact blueprints and ingredient quantities are in the pinned ExportRecipes above. GenericWarframeChassis.png, GenericWarframeHelmet.png, GenericWarframeSystem.png are the precise game icons, verified in [ExportManifest](https://content.warframe.com/PublicExport/Manifest/ExportManifest.json!00_ehMKQnsEgivLa9zKMNr0HQ) SHA-256 `f5094baef2765ee4a9c629d8fee53b75f199c4d7398281d0fd912e4ff57e421a` and existing catalogue image identities. Day/night distinction is in the official labels; art is shared in the game. Blueprint art uses Nexus's existing blueprint representation.
- [Official DE drop table](https://www.warframe.com/droptables) checked 2026-12-26, HTML SHA-256 `2573a0692ff6aea9d800653e4889bf352c11c974c83e6d64948c65711a5f33cb`: Uranus/Titania (Assassination), day rotation A/night B, each of three blueprints 25.81% conditional on listed rotation. Both aspect blueprint chances 22.56%. Snapshot is retained as a fallback; a newer acquisition index takes precedence. No chance is assigned to the crafted output itself. Source names and date are kept, original user inventory IDs unchanged. All six source ingredient IDs now exist, with separate blueprint IDs.

- Sagek Prime barrel correction: the pinned DE `SagekPrimeBarrelBlueprint` and `SagekPrimeStockBlueprint` records have the exact same `resultType` and identical formula fields apart from `uniqueName`. Published drop rows identify `Sagek Prime Barrel Blueprint`; no Stock reward is asserted. Only the exact pair can canonicalize, and only with positive published source evidence. The historic Stock ID stays directly accessible for old references and is not rewritten into inventory. Crafting uses the canonical barrel blueprint and all three exact resource ingredients and quantities; the old alias is hidden from general discovery only while the canonical identity is active.
