# Публикация Nexus

Официальный репозиторий: https://github.com/AEFSepha/WarframeNexus.

## Автоматический выпуск

1. Измени `workspace.package.version` в Cargo.toml и обнови Cargo.lock через Cargo.
2. Добавь описание в `docs/releases/НОМЕР.md`. Прогони fmt, Clippy и тесты.
3. Опубликуй изменения в main. Создай и отправь тег, совпадающий с версией: например, `git tag v0.1.3`, затем `git push origin v0.1.3`.
4. Workflow **Windows release** проверит код, загрузит чистый каталог, соберёт установщик и SHA256SUMS.txt, сохранит артефакты и создаст черновик релиза. После успешной загрузки обоих файлов релиз станет публичным и latest.

При существующем релизе workflow не перезаписывает его файлы. При ошибке публикации черновик не предлагается приложению как обновление: исправь причину и продолжи выпуск вручную. Не заменяй EXE уже опубликованной версии; выпускай новый номер. Последовательные релизы не отменяют друг друга.

CI **Windows CI** запускается для main, pull requests и вручную: форматирование, Clippy и unit-тесты. Сетевые игровые источники для unit-тестов не нужны; выпуск каталога требует сеть. Персональные токены в Secrets не нужны: release-job использует краткоживущий GITHUB_TOKEN с contents:write, остальные проверки — contents:read.

## Ручной выпуск

```powershell
powershell -NoProfile -File scripts/build-installer.ps1 -Compiler 'C:/Program Files (x86)/Inno Setup 7/ISCC.exe'
gh release create v0.1.3 dist/WarframeNexus-0.1.3-Setup-x64.exe dist/SHA256SUMS.txt --verify-tag --draft --title 'Warframe Nexus 0.1.3' --notes-file docs/releases/0.1.3.md
gh release edit v0.1.3 --draft=false --latest
```

Скрипт находит app-local VC143 Runtime через vswhere; параметр -Runtime задаёт его явно. Для другой папки каталога используй -Catalog. Публикуй только EXE и SHA256SUMS.txt из одной сборки; рабочая data, кеши, логи и инструменты остаются локальными.

Перед выпуском проверь установку и переход с предыдущей версии с сохранением данных. Результаты проверок фиксируются в windows-validation.md. Подробности клиентской проверки — в [app-updates.md](app-updates.md).
