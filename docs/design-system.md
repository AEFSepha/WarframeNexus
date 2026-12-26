# Дизайн-система


Переносимые принципы: компактный плавающий Dock; крупные самостоятельные иконки; закруглённая внешняя оболочка; светлая верхняя граница; тёмные полупрозрачные слои; независимые соседние панели; увеличение иконки при наведении. Warframe-адаптация использует собственные темы и золотой акцент Umbra.

В `nexus-glass` централизованы палитры background/surface/foreground/muted/accent/border, непрозрачность фона каждой темы и базовые компоненты panel/button. Радиус панели 20 px, кнопки 12 px. Размеры задаются в логических пикселях GPUI. Это начальная библиотека, не все компоненты ТЗ. Для Orokin фон плотнее, чтобы тёмный текст оставался читаемым поверх тёмного рабочего стола.

Balanced запрашивает `WindowBackgroundAppearance::Blurred`, Performance — Opaque. Внутренние панели имеют полупрозрачную заливку, границу и тень. Blur внутри сцены и оптическое преломление пока отсутствуют. Hover-увеличение дискретное; пружинная интерполяция и настройка reduced motion ещё не реализованы.

Системная тема, импорт/экспорт тем, курсорные блики, контекстные панели и Spotlight-поиск — следующие работы. Нужна проверка читаемости, контраста и вёрстки в живом окне, включая минимальный размер 1024×640.


## 0.7.0 preview — native workspace refinement

Product: an everyday Warframe reference, collection, build and farming instrument. Character: precise, calm, technical. World: Orbiter instrumentation and Umbra Glass; retain IBM Plex Sans, actual game silhouettes, gold selection. Moments: gear artwork and star-chart canvas. Signature: quiet gold focus and explicitly dated source evidence.

- Unslop (Damir Sokolovsky / @heydamir, CC BY 4.0), Taste Skill (Leonxlnx, MIT), Emil Kowalski design engineering, Open UI and Awesome DESIGN.md inform the design pass. Native GPUI only, no React runtime; React Bits informed interaction logic. Real asynchronous states and stable geometry, precise item IDs and explicit unknown values take precedence. Generic menu/action symbols use Lucide SVGs pinned at d12716834ef2abe45c351e72f023ab69b6738fe2; preserve Warframe-specific icons. See licenses/LUCIDE-LICENSE.txt (ISC plus Feather MIT).
- Controls use 36px base height, 8px control radius, visible keyboard focus and actual labels. Sidebar width changes from the current position; compact automatic state is distinct from saved wide preference. Translucency remains enabled in balanced mode; minimum shell alpha 0xd0 is derived from a conservative contrast model against black/white wallpapers. Validate native blur separately.
- Search palette owns its own input, generation, results, focus and selection; background page stays in place. Enter selects the current result, arrows/Tab select, Escape closes and restores focus. Section switches are instant; reduced motion is independent of glass and also respects Windows client-area animation preference. No perpetual decorative UI effects.
- Density, stable images, no false numbers, narrow 720x480 / 800x600, accessible states, and no new opaque fullscreen OCR claims. Design references are inspiration only, not copied brand assets.
