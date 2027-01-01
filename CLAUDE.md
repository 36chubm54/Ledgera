# Ledgera — CLAUDE.md

Персональный финансовый учёт (desktop). Три кодовые базы в одном репозитории:

- **Python / Tkinter** — текущий production UI (`v2.6.x`), SQLite runtime. Точка входа `main.py`. **Заморожен:** новых фич нет, правки только чтобы не ломались CI-сборки (pytest, pyright, PyInstaller) после изменений в Rust/bridge.
- **Rust** `rust/ledgera_engine` — v3 engine (workspace: `core`, `storage`, `sync`, `ffi` = PyO3 `ledgera_core`, `kotlin_ffi` = UniFFI).
- **Kotlin Compose Desktop** `kotlin/ledgera-ui` — v3 beta.1 клиент, идёт к feature parity с Tkinter через Rust UniFFI.
- **Android** `kotlin/ledgera-android` — клиент с собственной нумерацией версий (с 0.1.0). Интерфейс берёт из `ledgera-ui/src/commonMain`, общий с настольным код JVM — из `src/jvmShared`, своё — из `src/androidMain`.

Ветка `v3.0.0-beta.2`; живой план — `docs/v3_beta_plan.md`, карта модулей — `docs/architecture.md`, клавиатура Kotlin — `docs/keyboard-architecture.md`, решения — `docs/adr/`. Читай их перед изменениями в соответствующей области вместо угадывания.

## Команды

```bash
# Python
pip install -r requirements-dev.txt          # + requirements-pdf.txt для PDF
python main.py
python -m pytest -q                          # Tk-тесты сами скипаются без Tcl/Tk
python -m pytest -q tests/test_<area>.py     # предпочитай точечный прогон
ruff check . && ruff format --check .        # line-length 100

# Rust (из rust/ledgera_engine)
cargo test
cargo clippy --all-targets -- -D warnings    # CI падает на любом warning
maturin develop                              # быстро: локальная пересборка ledgera_core (нужен активный venv)
maturin build --out dist/wheels \
  && python -m pip install --ignore-installed --no-deps dist/wheels/*.whl
                                             # прогоняй перед push: в CI ветки v3 Python не проверяется

# Kotlin (из корня; Gradle 9.9.4, JDK 21)
./gradlew :ledgera-ui:desktopTest            # сам собирает Rust kotlin_ffi и UniFFI-биндинги
./gradlew :ledgera-ui:desktopRun
./gradlew :ledgera-ui:check                  # включает verifyLocalizationCatalogs
./gradlew :ledgera-ui:traceHotkeys           # самопроверка реестра шорткатов

# Android (отдельная сборка Gradle; нужны Android SDK и NDK из gradle/libs.versions.toml, путь в ANDROID_HOME)
./gradlew -p kotlin/ledgera-android :shared:testAndroidHostTest   # тесты кода androidMain на компьютере (Robolectric)
./gradlew -p kotlin/ledgera-android :app:assembleDebug   # для эмулятора: -Pledgera.abis=arm64-v8a,x86_64
```

`kotlin_ffi` собирает OpenSSL для SQLCipher (ADR 0013). На Windows нужны обычный Perl (`OPENSSL_SRC_PERL=<путь к perl.exe>`; Perl из Git Bash не подходит) и NASM в `PATH`. Первая сборка идёт около 16 минут.

Rust-путь в Python включается env `LEDGERA_ENABLE_RUST_CORE=1`; `LEDGERA_FORCE_PYTHON_FALLBACK=1` его перебивает. Изменения в bridge/обёртках проверяй в **обоих** режимах (`tests/test_ledgera_bridge.py`, `tests/test_*_core_wrapper.py`).

## Архитектурные правила

- Python-слои: `domain` (immutable сущности, без I/O) → `app` / `services` → `infrastructure` / `storage` → `gui`. `app` не импортирует `gui` и `infrastructure.*repository`; это проверяет `tests/test_architecture_boundaries.py` — не обходи его.
- Импортируй напрямую из пакетов (`core/`, `support/`), compatibility-фасады удалены — не возвращай их.
- Rust ↔ Python только через `bridge/ledgera_bridge.py`, обмен только примитивами (`int/float/str/bool/dict/list`). Python владеет публичными API, dataclass-ами, user-facing валидацией и fallback.
- Kotlin ↔ Rust только через UniFFI: определение — UniFFI proc-macros в `rust/ledgera_engine/kotlin_ffi/src` (`#[derive(uniffi::Record)]`, `#[uniffi::export] impl LedgeraEngine`; udl нет, биндинги генерируются из собранной библиотеки), сгенерированный код — пакет `app.ledgera.engine` (в `build/`, не редактировать), рукописные адаптеры — `app.ledgera.bridge`. ViewModel зависят от узких capability-интерфейсов, не от всего `RustEngineAdapter`. Не делать Kotlin→Python мост.
- Мутирующие операции в Rust storage (платежи по долгам, переводы, удаления с перенумерацией `records.id` / `debts.id`) — в одной транзакции вместе с ремапом связей.
- Поведение Kotlin/Rust должно совпадать с legacy Python-контрактом (форматы CSV/XLSX, заголовки, идемпотентность). Если расходишься с Python — это баг, если иное не записано в плане.
- Деньги: `base_currency` — хранение (`amount_base`), `display_currency` — только отображение. Не смешивать и не пересчитывать исторические суммы.
- Логи на seam-уровне — без путей к БД, сумм, тегов, описаний и прочих финансовых данных.

## Локализация

- Python: `locales/ru.txt`, `locales/en.txt` (`key=value`), доступ через `gui.i18n.tr(key, **fmt)`.
- Kotlin: `kotlin/ledgera-ui/src/commonMain/composeResources/files/i18n/{en,ru,kk}.tsv` (`source<TAB>translation`). Любой новый ключ — во **все три** файла, иначе `check`/`desktopJar` упадут.
- Никаких захардкоженных пользовательских строк; числа/даты — через региональное форматирование, ввод сумм нормализуется на границе записи.

## Осторожно

- `finance.db`, `data.json`, `currency_*.json`, `backups/`, `exports/` в корне — реальные пользовательские данные (в `.gitignore`). Не изменять, не удалять, не использовать в тестах; для экспериментов — копия во временной директории.
- Секреты (API key курсов) — только secure storage / env `LEDGERA_EXCHANGE_RATE_API_KEY`, никогда в `currency_config.json`.
- `build/`, `dist/`, `installer_dist/`, `rust/ledgera_engine/target*`, `.codex-cargo-target/` — артефакты, не трогать и не читать без нужды.
- Путь проекта содержит кириллицу и пробелы — всегда кавычки; файлы читать/писать в UTF-8.
- Локально `:ledgera-ui:desktopTest` падает с `ClassNotFoundException` на всех тест-классах: JVM читает Gradle `@argfile` в Cp1251 и портит кириллический путь. Запускай через ASCII-диск: `subst L: "<путь к project>"`, `cd L:\`, `.\gradlew.bat ...`, затем `subst L: /D`. В CI проблемы нет.
- Python-сборка заморожена: новую функциональность делать в Rust/Kotlin. Но изменения в Rust `ffi` / `core` не должны ломать Python-тесты и сборку в GitHub Actions — проверяй `maturin build` + targeted pytest.

## Процесс

- Коммиты в стиле Conventional Commits: `fix: ...`, `feat(scope): ...`, `test: ...`, `refactor: ...` — английский, императив.
- Заметные изменения — запись в `CHANGELOG.md` → `[Unreleased]` (Keep a Changelog). При завершении beta-слайса обновить статус в `docs/v3_beta_plan.md`.
- Новая логика — с тестами рядом с существующими (`tests/test_*.py`, `cargo test` в крейте, `kotlin/ledgera-ui/src/*Test`).

## Agent skills

### Issue tracker

Спецификации и задачи лежат в Claude Docs, не на GitHub: репозиторий открытый. См. `docs/agents/issue-tracker.md`.

### Triage labels

Пять стандартных меток, пишутся строкой `Status:` у задачи. См. `docs/agents/triage-labels.md`.

### Domain docs

Один контекст: `CONTEXT.md` и `docs/adr/` в корне. См. `docs/agents/domain.md`.
