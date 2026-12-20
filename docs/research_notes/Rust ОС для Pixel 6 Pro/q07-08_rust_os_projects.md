# Q7–Q8: ОС, написанные преимущественно на Rust, и Rust-ОС на реальных смартфонах

Дата сбора: 2026-12-18 (reference date). Время снятия данных GitHub API: 2026-12-18 ~18:58 UTC.
Метки статуса: НЕ ПОДТВЕРЖДЕНО / НЕ НАЙДЕНО / НЕИЗВЕСТНО / ЧАСТИЧНО ПОДТВЕРЖДЕНО. Классы доказательств A–H из MASTER_RESEARCH_PROMPT §6.

## 0. Ключевые выводы (только то, что подтверждено ниже)

- **Q8 (смартфоны):** найдены три документированных случая загрузки Rust-ориентированной ОС на **коммерческих смартфонах**. Ни один не доходит до рабочего сенсорного ввода, сотовой связи или ежедневного использования:
  1. **Redox OS на Google Pixel 3**, сентябрь 2025. Официальные новости Redox: «currently only the screen is working». Есть фото экрана входа Orbital. Способ загрузки в открытых мной источниках не описан (Q8-01).
  2. **Redox OS на BlackBerry KEY2 LE**, 21 сентября 2025. Путь загрузки: U-Boot (Qualcomm, наработки postmarketOS) → UEFI → загрузчик Redox → экран входа. Автор пишет: «there are no touch drivers etc.». Загрузчик пришлось пропатчить, pcid отключить; загрузка «temperamental» (Q8-02, Q8-03).
  3. **Kestrel (framekernel на Rust) на OnePlus 6 (SDM845)**: по собственной документации проекта первая загрузка 2026-11-16, BusyBox shell по USB-консоли 2026-12-14. Дисплей работает только как framebuffer от загрузчика; touch, display driver, USB stack, modem отнесены к «later». Источник один (репозиторий автора), независимого подтверждения нет (Q8-04).
- Redox в итогах 2025 года сам называет эту работу «**a first attempt** at running Redox on a smartphone» (Q8-05). Сообщений о продолжении (touch, modem) в новостях Redox до ноября 2026 включительно НЕ НАЙДЕНО.
- Для Asterinas, Theseus, moss, ArceOS, Hermit, Maestro, Twizzler, Aero, Kerla доказательств запуска на телефоне НЕ НАЙДЕНО. По их документации AArch64 у них либо работает только в QEMU, либо не поддерживается.
- Tock и Hubris рассчитаны только на микроконтроллеры (Cortex-M и RISC-V, 32 бит). На прикладном процессоре смартфона они архитектурно неприменимы: Hubris «Designed for 32-bit microcontrollers with region-based memory protection».

---

## 1. Research matrix

| Q | Подвопрос | Нужное доказательство | Лучший первичный источник | Дата/версия | Найдено | Статус |
|---|---|---|---|---|---|---|
| 7 | Определение «primarily Rust» | Язык ядра, где сосредоточен unsafe/C/asm | README и lib.rs проектов, linguist API | 2026-12-18 | См. §3.1 | Определение рабочее (F) |
| 7 | Redox: архитектура, AArch64, платы | Book, README, новости | doc.redox-os.org, gitlab | 2024–2026 | Микроядро; AArch64 «with limitations»; RPi 3B+/4, Amlogic UART | A/B |
| 7 | Theseus: AArch64, активность | README, commits API | github theseus-os | последний коммит 2024-09-22 | AArch64 только в QEMU, сборка частичная | A |
| 7 | Asterinas: AArch64, unsafe | README, анонс 0.19, kernel/src/lib.rs | github, asterinas.github.io | v0.19.0, 2026-10-12/13 | AArch64 Tier 2, только QEMU `virt` | A |
| 7 | Tock: платы, unsafe в capsules | boards/README.md, capsules lib.rs | github tock | 2.3.0, 2026-10-08 | Cortex-M/RISC-V; `#![forbid(unsafe_code)]` | A |
| 7 | Hubris: цели, production | README, reference, блог Oxide | hubris.oxide.computer, oxide.computer/blog | 2025-12-11 | SP Oxide на Hubris (STM32H7) | A/B |
| 7 | Прочие (Hermit, Kerla, Aero, ArceOS, rCore, Maestro, Twizzler, moss) | README, commits API | github | 2026-12-18 | §4 | A (по README) |
| 8 | Rust-ОС на коммерческом смартфоне | Первичный отчёт с устройством и наблюдаемым состоянием | новости Redox, блог автора, docs Kestrel | 2025-09 / 2026-11/12 | 3 случая | B |
| 8 | Дисплей, ввод, сотовая связь, daily driver | То же | То же | — | Дисплей: framebuffer или экран входа. Ввод: нет. Сотовая связь: нет | E для cellular и daily driver |

---

## 2. Evidence ledger

### Q7

| ID | Утверждение | Доказательство (дословно / результат) | Источник | Дата/версия | Класс | Ограничения |
|---|---|---|---|---|---|---|
| Q7-01 | Redox — ОС на микроядре, «full-featured OS», не только ядро | «Redox uses a microkernel architecture… Redox _is not_ just a kernel, it's a **full-featured operating system**… Redox uses the COSMIC desktop apps» | https://gitlab.redox-os.org/redox-os/redox/-/raw/master/README.md | master на 2026-12-18 | A | — |
| Q7-02 | Поддержка AArch64 в Redox ограниченная | Таблица совместимости: «ARM 64-bit (aarch64) with limitations». Страница ARM64 в Book: «(ARM64 has limited support)» | https://gitlab.redox-os.org/redox-os/book/-/raw/master/src/hardware-support.md ; https://gitlab.redox-os.org/redox-os/book/-/raw/master/src/aarch64.md | master на 2026-12-18 | A | Что именно ограничено, не перечислено |
| Q7-03 | Ядро Redox содержит каталоги arch `aarch64`, `riscv64`, `x86`, `x86_64` | GitLab API tree `src/arch` → `['aarch64','riscv64','x86','x86_64','x86_shared','mod.rs']` | https://gitlab.redox-os.org/api/v4/projects/redox-os%2Fkernel/repository/tree?path=src/arch | 2026-12-18 | A | Наличие кода ≠ поддержка платы |
| Q7-04 | Redox на Raspberry Pi 3B+: старый отчёт «Boots to UART serial console (pl011)» на 0.8.0 | Строка hw-reports: «Raspberry Pi \| 3 Model B+ \| 0.8.0 \| Unknown \| server \| ARM64 \| U-Boot \| Boots to UART serial console (pl011)». В новости о 0.9.0: «partial support for Raspberry Pi 3B+» | https://gitlab.redox-os.org/redox-os/book/-/raw/master/src/hw-reports.md ; https://www.redox-os.org/news/release-0.9.0/ | 0.8.0 / 0.9.0 | A | Отчёт в разделе «Older Reports» |
| Q7-05 | Redox на Raspberry Pi 4 дошёл до экрана входа Orbital (окт. 2024), USB не готов | «Raspberry Pi 4 Is Booting!! Jeremy Soller got the Raspberry Pi 4 board to show the Orbital login screen. We still need to work on USB support…» | https://www.redox-os.org/news/this-month-241031/ | Oct 2024 | B | Других источников о состоянии RPi4 в 2026 не открывал |
| Q7-06 | ARM64 в Redox в 2026: UART Amlogic S905W2, многоядерность, динамическая линковка | Июль 2026: «Amlogic Meson UART ARM64 Support… tested using Amlogic S905W2… Fixing FP register corruption, PTE shareability, DeviceTree panics». Август 2026: «lbecher implemented multi-core support for AArch64/ARM64… More testing need to done». Декабрь 2025: «Dynamic Linking On ARM64!» | https://www.redox-os.org/news/this-month-260731/ ; https://www.redox-os.org/news/this-month-260831/ ; https://www.redox-os.org/news/this-month-251231/ | 2025-12 – 2026-08 | B | Новости проекта, отдельной проверки нет |
| Q7-07 | relibc (libc Redox) написан на Rust, кроме libm | «Relibc (our C library implementation) is almost 100% Rust (excluding libm)» | https://www.redox-os.org/news/release-0.9.0/ | 0.9.0 (тег 2024-09-07) | B | Самооценка проекта |
| Q7-08 | Последний тег Redox — 0.9.0 (2024-09-07). Разработка активна: коммиты 2026-12-17 | Tags API: `0.9.0 2024-09-07`, `0.8.0 2022-11-23`. Kernel: `f3df0305 2026-12-17 "uart_pl011: keep fw-configured framing when enabling FIFO"`. Build system: `77ac29949bb3 2026-12-17` | GitLab API; https://api.github.com/repos/redox-os/redox/commits | 2026-12-18 | A | hw-reports упоминают «0.10.0 (alpha)», но тега 0.10.0 нет |
| Q7-09 | В планах Redox на 2025/26 упомянуто партнёрство с вендорами серверов x86_64/ARM64/RISC-V. Мобильных целей в найденном фрагменте нет | «Whether it's x86_64/amd64, Aarch64/ARM64, or RISC-V 64, we will have to find a vendor…» | https://www.redox-os.org/news/development-priorities-2025-09/ | Sep 2025 | B | Документ целиком не разбирал |
| Q7-10 | Theseus: ОС с нуля на Rust, «intralingual design». Целевые среды: «high-end embedded systems or edge datacenter» | README: «Theseus is under active development, and although it is not yet mature, we envision that Theseus will be useful in high-end embedded systems or edge datacenter environments.» | https://github.com/theseus-os/Theseus (README) | ветка theseus_main | A | Архитектуру (SAS/SPL) по статье OSDI'20 здесь не проверял, этим занят другой исследователь |
| Q7-11 | AArch64 в Theseus только частичная и только в QEMU | «Support for Theseus on aarch64 is an ongoing effort, but most of the core subsystems are complete… Doing a "full" build of all Theseus crates isn't yet supported on aarch64». Реальное железо: «tested… Intel NUC devices, various Thinkpad laptops, and Supermicro servers» (x86) | README Theseus | — | A | — |
| Q7-12 | Последний коммит в Theseus — 2024-09-22 | `1fbfe567075a 2024-09-22 "Makefile: add support for building on FreeBSD (#1103)"`, pushed_at 2024-09-22 | https://api.github.com/repos/theseus-os/Theseus/commits?sha=theseus_main | снято 2026-12-18 | A | Вывод «заброшен» не делаю. Активность в других ветках или репозиториях НЕИЗВЕСТНА |
| Q7-13 | Asterinas: Linux-совместимое ядро общего назначения на Rust, архитектура «framekernel», unsafe сосредоточен в OSTD | «Unsafe Rust is confined to a small, auditable framework called OSTD, while the rest of the kernel is written in safe Rust». «supports 240+ Linux system calls». Экспериментальный дистрибутив Asterinas NixOS | https://github.com/asterinas/asterinas (README) | main 2026-12-18 | A | «240+» указано в README, сам не проверял |
| Q7-14 | Основной крейт ядра Asterinas объявляет `#![deny(unsafe_code)]` | `kernel/src/lib.rs`: `#![deny(unsafe_code)]` | https://raw.githubusercontent.com/asterinas/asterinas/main/kernel/src/lib.rs | main 2026-12-18 | A | `deny` (в отличие от `forbid`) можно переопределить локально через `allow`. Есть ли такие переопределения, НЕ ПРОВЕРЕНО |
| Q7-15 | Уровни поддержки ISA в Asterinas: x86-64 Tier 1; x86-64 TDX, ARM64, RISC-V 64 Tier 2; LoongArch 64 Tier 3 | Таблица «Deployment Platform \| Tier» и определения уровней: «Tier 2: Actively developed with basic functionality working… full test suite is not yet covered» | README Asterinas | main 2026-12-18 | A | — |
| Q7-16 | AArch64 в Asterinas 0.19 работает только на QEMU `virt` и поднимает BusyBox shell | Анонс 0.19 (Hongliang Tian, 2026-10-13): «AArch64 enters as a Tier 2 platform» на «QEMU's `virt` machine» с «GICv3… generic timer… PL031 RTC… PL011 UART and virtio-mmio devices»; «runs a BusyBox shell»; «minimal but usable» | https://asterinas.github.io/2026/10/13/announcing-asterinas-0.19.0.html | 0.19.0 | A (цитаты получены через WebFetch-резюме) | Реального ARM-железа в анонсе нет |
| Q7-17 | Приоритет Asterinas на 2026 — x86-64 VM, в том числе конфиденциальные | «In 2026, our priority is to advance project maturity toward production readiness, specifically targeting standard and confidential virtual machines on x86-64.» Долгосрочно: «data centers, autonomous vehicles, and embodied AI» | README Asterinas | — | A | Мобильные устройства среди целей не упомянуты |
| Q7-18 | В Asterinas 0.19 появились подсистема DRM и Rust-native модель устройств `aster-device` | Анонс: DRM core, `/dev/dri`, GEM dumb buffers, KMS, «Xorg… modesetting… Mesa's software OpenGL». `aster-device` — «written entirely in safe Rust» | Анонс 0.19 | 2026-10-13 | A | Только программный рендеринг |
| Q7-19 | Tock — встраиваемая ОС для Cortex-M и RISC-V: Rust-ядро плюс изоляция через MPU | «designed for running multiple concurrent, mutually distrustful applications on Cortex-M and RISC-V based embedded platforms… Tock uses memory protection units to isolate applications» | https://github.com/tock/tock (README) | master | A | — |
| Q7-20 | Capsules (драйверы) Tock запрещают unsafe на уровне крейта | `capsules/core/src/lib.rs` и `capsules/extra/src/lib.rs`: `#![forbid(unsafe_code)]` | https://raw.githubusercontent.com/tock/tock/master/capsules/core/src/lib.rs ; …/capsules/extra/src/lib.rs | master 2026-12-18 | A | Крейты kernel/arch/chips этим не покрыты |
| Q7-21 | Список плат Tock: Cortex-M0+/M3/M4/M7/M33, RISC-V (FE310, ESP32-C3, OpenTitan EarlGrey, LiteX), QEMU (rv32/rv64 virt, MPS2, i486). Ни одного Cortex-A/AArch64 | boards/README.md, например «OpenTitan Earlgrey on CW310 \| RISC-V RV32IMC», «QEMU i486 Q53». Out-of-tree проекты: «OpenSK», «OpenTitan», «Tock-on-Titan (golf2, papa, ARM Cortex-M3, H1)» | https://raw.githubusercontent.com/tock/tock/master/boards/README.md | master 2026-12-18 | A | Список out-of-tree не доказывает, что эти проекты используются в продуктах |
| Q7-22 | Последний релиз Tock: 2.3.0 (2026-10-08); предыдущий 2.2 (2025-01-06) | Releases API | https://api.github.com/repos/tock/tock/releases | 2026-12-18 | A | — |
| Q7-23 | Tock используется в Ti50 (Google Security Chip) | Первичный источник не найден. WebSearch по «Ti50 firmware Tock OS…» нашёл документацию Ti50/GSC без упоминания Tock | — | — | E (НЕ ПОДТВЕРЖДЕНО) | — |
| Q7-24 | Hubris: ОС для глубоко встраиваемых МК. Ядро в privileged mode, задачи и драйверы в unprivileged. Ресурсы распределяются статически | «Designed for 32-bit microcontrollers with region-based memory protection and kiB to MiB of RAM and Flash… Tasks… running entirely in the processor's unprivileged mode(s)… Drivers live in tasks, not the kernel». «We have chosen fixed system-level resource allocation rather than dynamic» | https://hubris.oxide.computer/reference/ | снято 2026-12-18 | A | — |
| Q7-25 | Hubris: «no C code», ~2000 строк Rust в ядре (заявление сайта) | Сайт: «…in about 2000 lines of Rust». Ограничения: «no runtime task creation… no privileged driver code, and no C code» | https://hubris.oxide.computer/ | снято 2026-12-18 | B (через WebFetch-резюме) | Число строк не проверял |
| Q7-26 | ABI системных вызовов Hubris описан для ARMv6-M/v7-M/v8-M и RISC-V. ARM — «most mature Hubris port» | Оглавление reference: «7.1.1. ARMv6-M / ARMv7-M / ARMv8-M 7.1.2. RISC-V»; «ARM-inspired terminology, because that's the most mature Hubris port» | https://hubris.oxide.computer/reference/ | — | A | Есть ли RISC-V платы в дереве, не проверял |
| Q7-27 | Unsafe в Hubris: «The bulk of both the Hubris kernel and our applications are written in safe Rust, with careful sprinklings of unsafe Rust where required» | Цитата | https://hubris.oxide.computer/reference/ | — | A | Количественных данных нет |
| Q7-28 | Hubris работает в service processor серверов Oxide (Cortex-M7 STM32H7, sled Cosmo) | «The Service Processor runs our custom operating system, Hubris… Our Service Processor uses a Cortex-M7 STM32H7» | https://oxide.computer/blog/cosmo-sp | 11 Dec 2025 | A | Тираж и масштаб развёртывания НЕИЗВЕСТНЫ |
| Q7-29 | В репозитории Hubris выпускаются firmware-релизы root of trust «oxide-rot-1» | Releases: `oxide-rot-1-v1.43.0 2026-12-15`, `v1.42.0 2026-12-14`, `v1.41.0 2026-12-08` | https://api.github.com/repos/oxidecomputer/hubris/releases | 2026-12-18 | A | То, что RoT работает на LPC55S69, видел только в сниппете поиска: НЕ ПОДТВЕРЖДЕНО первоисточником. В README есть app `lpc55xpresso` |
| Q7-30 | Платы Hubris в README: STM32F3/F4 Discovery, LPCXpresso55S69, STM32G0/H7 Nucleo, Gemini bringup | `cargo xtask dist app/...` для этих плат | https://raw.githubusercontent.com/oxidecomputer/hubris/master/README.mkdn | master | A | — |
| Q7-31 | Hermit: «Rust-based, lightweight unikernel». x86_64, aarch64 и riscv64 через QEMU | README: «If you want to build the kernel for aarch64… riscv64…»; запуск `qemu-system-aarch64 -machine virt,gic-version=3` | https://github.com/hermit-os/kernel | v0.13.2 (2026-03-13); loader-0.5.9 (2026-11-21) | A | Реальные ARM-платы в README не указаны |
| Q7-32 | Kerla больше не поддерживается. Только x86_64, Linux ABI | «This software is no longer maintained… check out my new project FTL». «Supports x86_64.» Последний коммит 2026-02-23 (обновление README). Флаг archived=false | https://github.com/nuta/kerla | 2026-02-23 | A | — |
| Q7-33 | Aero: монолитное UNIX-подобное ядро, ориентированное на «modern PC features» | «follows the monolithic kernel design… Long Mode, 5-level paging, and SMP». Последний коммит 2025-04-07 | https://github.com/Andy-Python-Programmer/aero | 2025-04-07 | A | Явного списка ISA нет. AArch64 не упомянут |
| Q7-34 | ArceOS: модульная ОС / unikernel. x86_64, riscv64, aarch64, loongarch64. Платформы QEMU; есть пример платформы `axplat-aarch64-raspi` | «Architecture: x86_64, riscv64, aarch64, loongarch64»; «Platform: QEMU pc-q35 (x86_64), virt (riscv64/aarch64/loongarch64)»; `make MYPLAT=axplat-aarch64-raspi` | https://github.com/arceos-org/arceos | последний коммит main 2026-04-29 | A | Работа на Raspberry Pi подтверждена только инструкцией сборки, отчёта о запуске нет |
| Q7-35 | rCore больше не поддерживается. Исторически: AArch64 Tier 2 (QEMU, Raspberry Pi 3B+) | «NO LONGER MAINTAINED»; «AArch64(Tier 2): QEMU, Raspberry Pi 3B+». Последний коммит 2023-08-24 | https://github.com/rcore-os/rCore | 2023-08-24 | A | — |
| Q7-36 | Maestro: x86_64 и x86 поддерживаются, AArch64 только запланирован. «Do not use it in production!» | Таблица: «AArch64 \| 📅» (Planned); реализовано примерно 30% системных вызовов Linux | https://github.com/maestro-os/maestro | последний коммит 2026-12-03 | A | — |
| Q7-37 | Twizzler: исследовательская ОС (NVM, долгоживущие указатели). Ядро переписано на чистом Rust; запуск в QEMU | «rebuilt with our pure Rust implementation of the Twizzler kernel»; `cargo start-qemu` | https://github.com/twizzler-operating-system/twizzler ; doc/src/BUILD.md | последний коммит 2026-12-08 | A | ISA из прочитанного не установил: НЕИЗВЕСТНО |
| Q7-38 | moss: Linux-совместимое ядро на Rust и ассемблере AArch64. Async-ядро; 109 системных вызовов Linux; запускает userspace Arch Linux AArch64; эмуляция в QEMU | «written in Rust and AArch64 assembly»; «Currently implements 109 Linux syscalls»; «You will need QEMU for AArch64 emulation». Non-goals: «Production hardening» | https://github.com/hexagonal-sun/moss-kernel | последний коммит 2026-12-16 (libkernel v0.2.3); релизов нет | A | Запуск на реальном железе в README не задокументирован: НЕ ПОДТВЕРЖДЕНО |
| Q7-39 | Kestrel: framekernel на Rust, unsafe только в «trusted core». x86-64 и AArch64. 93.1% / 93.6% тестов LTP syscalls (самоотчёт) | README: «All `unsafe` code is in one small crate, the trusted core…»; «93.1% of the Linux Test Project's system call tests pass on x86-64 and 93.6% on AArch64». Лицензия GPL-2.0-only. Драйверы из Linux 7.3.5 переписаны вручную на safe Rust («Route B») | https://github.com/HackerShohag/kestrel (README, Documentation/driver-status.md) | pushed 2026-12-16 | B | Один автор; 1 звезда на GitHub; дату создания не получил (кончился лимит API); цифры LTP никто не проверял |

### Q8

| ID | Утверждение | Доказательство | Источник | Дата | Класс | Ограничения |
|---|---|---|---|---|---|---|
| Q8-01 | Redox запущен на **Google Pixel 3** (коммерческий смартфон), работает только экран | «Redox on Google Pixel! Jeremy Soller successfully ported Redox to Google Pixel 3! currently only the screen is working.» Фото с alt «Redox running on Google Pixel 3»: на экране телефона окно входа Orbital (поля Username/Password). Фото я открыл и просмотрел | https://www.redox-os.org/news/this-month-250930/ ; https://www.redox-os.org/img/hardware/google-pixel3.jpg | «By Ribbon and Ron Williams on Tuesday, September 30, 2025» | B | Цепочка загрузки, SoC-драйверы, ветки кода, воспроизводимость: НЕИЗВЕСТНО. Ввод нет («only the screen»). Сотовая связь: нет |
| Q8-02 | Redox запущен на **BlackBerry KEY2 LE** до экрана входа; клавиатура не работает | Новость Redox: «Paul Sajna (sajattack) ported Redox to BlackBerry KEY2 LE, currently the keyboard is not working.» Фото с alt «Redox running on Blackberry KEY2 LE» | https://www.redox-os.org/news/this-month-250930/ | 2025-09-30 | B | — |
| Q8-03 | Метод для KEY2 LE: U-Boot (Qualcomm Android bootimg из наработок postmarketOS) → `bootefi` → загрузчик Redox (UEFI) → live-режим → экран входа. Требует патча DTB-парсера и удаления `pcid-spawner`; нестабилен; touch-драйверов нет | Блог: «U-Boot is a critical part… PostmarketOS developers… have created compatible Qualcomm U-Boot Android bootimg for a handful of devices»; `fastboot flash boot /tmp/u-boot.img`; патч `src/os/uefi/dtb.rs` («basically it turns all reads into 32-bit»); «pcid fails to launch because Redox doesn't have a pci controller for Qualcomm»; «it will most likely still be temperamental and require a few retries to boot»; «it should show the login prompt. This is the end of the road for now, because there are no touch drivers etc.» Образ: `redox_desktop_aarch64_2025-09-21_91_redox-live.iso.zst` | https://blog.paulsajna.com/redox-in-your-pocket/ (Paul Sajna, 21 Sep 2025) | 2025-09-21 | B (автор + подтверждение в новостях проекта; не независимо) | Последовательная консоль `picocom … eficonfig` относится к U-Boot, не к Redox. В посте модель названа просто «my smartphone»; «KEY2 LE» указано в новостях Redox |
| Q8-03a | Вторичное подтверждение: Hackaday | «Redox OS has no drivers for the touchscreen or anything else» (через WebFetch) | https://hackaday.com/2025/09/24/who-wants-a-rusty-old-smartphone/ (Tyler August) | 2025-09-24 | вторичный | Новой информации не добавляет |
| Q8-04 | **Kestrel на OnePlus 6 (`enchilada`, SDM845)**: ядро загружается через `fastboot boot` (только RAM, без записи разделов) на телефоне с OxygenOS и разблокированным загрузчиком. Self-test проходит; BusyBox shell работает по USB CDC-ACM консоли; консоль выводится на экран через framebuffer загрузчика | «**Status: boots and passes the whole self-test on a OnePlus 6** (first on 2026-11-16, on a phone with OxygenOS installed and the boot loader unlocked…)». «The kernel starts all eight CPUs, shows its console on the screen…». «What it has, as tried on one phone (2026-12-14)». UFS только на чтение, кроме `userdata`. Driver-status: «Touch screen (Synaptics RMI4) … later»; «Display (DPU, DSI, panel) … later»; «Bluetooth, modem (IPA), sensors … later»; «DWC3 USB controller… later» | https://raw.githubusercontent.com/HackerShohag/kestrel/main/Documentation/arch/arm64/oneplus-enchilada.md ; https://raw.githubusercontent.com/HackerShohag/kestrel/main/Documentation/driver-status.md | 2026-11-16 / 2026-12-14 | B (один источник, самоотчёт) | Фото, видео и независимых отчётов не найдено. Проекту на 2026-12 меньше месяца с момента загрузки на телефоне. «Primarily Rust»: драйверы — ручные переводы C-драйверов Linux на Rust (Route B) |
| Q8-05 | Redox называет свою работу 2025 года «первой попыткой» | «And a first attempt at running Redox on a smartphone!» | https://www.redox-os.org/news/this-month-251231/ («By Ribbon and Ron Williams on Wednesday, December 31, 2025») | 2025-12-31 | A | — |
| Q8-06 | В ежемесячных новостях Redox с октября 2025 по ноябрь 2026 продолжения работ по телефонам (Pixel, BlackBerry, OnePlus, Qualcomm, touchscreen) НЕ НАЙДЕНО | grep по 29 страницам новостей (2024-10 … 2026-11): совпадения «Pixel/BlackBerry» только в выпуске 2025-09 (и «Pixelcannon» — название игры) | redox-os.org/news/* | снято 2026-12-18 | E | Matrix-чат, MR в GitLab и личные блоги не просматривал |
| Q8-07 | Фото «Redox на Lumia» из 2015 года — не доказательство загрузки на телефоне | TWIR 6 (Ticki, 7 Nov 2015) показывает под заголовком «What does it look like? ;)» изображение `assets/raw/master/fun/mobile.jpg`. Текстового утверждения о запуске нет. Файл лежит в каталоге `fun/`. Issue #367 «Did Redox actually boot up on a phone???» закрыт; комментарии через API недоступны (401) | https://www.redox-os.org/news/this-week-in-redox-6/ ; https://gitlab.redox-os.org/redox-os/redox/-/work_items/367 | 2015 | E (не доказательство) | Ответ мейнтейнеров в issue НЕИЗВЕСТЕН |
| Q8-08 | AginxOS (Pixel 5) — **не** Rust-ОС: Linux kernel + Rust userspace | «AginxOS is the phone host OS: Linux kernel (drivers) + Rust userspace»; «ARCHIVED — first-generation line, frozen 2026-09-05» | https://github.com/yinnho/aginxos (README) | 2026-09 | A (для классификации) | Смежный случай. Под определение Q8 не подходит |
| Q8-09 | Asterinas, Theseus, moss, Hermit, ArceOS: AArch64 документирован только для QEMU (или не документирован). Загрузки на телефоне НЕ НАЙДЕНО | См. Q7-11, Q7-16, Q7-31, Q7-34, Q7-38 | — | 2026-12-18 | E | — |
| Q8-10 | Tock и Hubris на прикладном процессоре смартфона неприменимы по своим целевым платформам (32-битные МК с MPU) | Q7-19, Q7-21, Q7-24 | — | — | F (вывод) | Использование в secure element или сопроцессоре телефона в этом поиске НЕ НАЙДЕНО |
| Q8-11 | Смежное, не Rust-ОС: Rust-компоненты внутри Linux/Android (например, Rust Binder) | В этой сессии не проверял (это область Q10). Fuchsia: страница fuchsia.dev/concepts/kernel язык Zircon не указывает | https://fuchsia.dev/fuchsia-src/concepts/kernel | 2026-12-18 | E (не проверено здесь) | То, что Zircon написан на C++, в этой сессии НЕ ПОДТВЕРЖДЕНО |

---

## 3. Сравнение

### 3.1 Определение «primarily written in Rust» (рабочее, класс F)

Проект включён в сравнение, если **ядро (kernel core) реализовано на Rust**, а C/C++ в ядре отсутствует или ограничен вспомогательными частями, и это подтверждено документацией проекта. Ассемблер для точек входа и переключения контекста допустим. Userspace и libc считаются отдельно. Rust-компоненты внутри C-ядра (Rust-for-Linux, Android Binder) под определение **не** подпадают. Linux kernel + Rust userspace (AginxOS) тоже не подпадает.

**Данные GitHub linguist API** (`/repos/{r}/languages`, снято 2026-12-18 ~18:58 UTC; доли от байт исходников):
- asterinas/asterinas: Rust 84.39%, C 10.26%, Shell 2.73%, Assembly 0.98%
- tock/tock: Rust 97.20%, Python 1.28%, Makefile 0.73%, Linker Script 0.47%
- oxidecomputer/hubris: Rust 94.25%, HTML 5.13%, Linker Script 0.39%
- theseus-os/Theseus: Rust 96.56%, Makefile 1.43%, Assembly 0.98%, C++ 0.21%, C 0.17%

**Ограничения linguist:** считаются байты, а не строки и не исполняемый код. Учитываются все файлы репозитория, включая тесты, примеры и инструменты; vendored-код и подмодули могут быть исключены или учтены неполно. Где лежит C в Asterinas (тесты, userspace или ядро), НЕИЗВЕСТНО: каталоги я не проверял. Не используйте эти числа как «процент Rust в ядре». Для Redox GitHub-зеркало `redox-os/redox` содержит только build system, поэтому linguist по нему для ОС в целом бессмыслен.

**Где unsafe/C/asm (только задокументированное):** Asterinas — unsafe ограничен OSTD, в `kernel/src/lib.rs` стоит `#![deny(unsafe_code)]`. Tock — capsules с `#![forbid(unsafe_code)]`. Hubris — «careful sprinklings of unsafe», «no C code». moss — «Rust and AArch64 assembly». Kestrel — unsafe только в trusted core (самоотчёт). Redox — relibc «almost 100% Rust (excluding libm)». Для Theseus, Hermit, ArceOS, Maestro, Twizzler, Aero, Kerla распределение unsafe/asm в этой сессии НЕ ПРОВЕРЕНО.

### 3.2 Сравнительная таблица (Q7)

Шкал зрелости нет. Колонка «Сигналы зрелости» перечисляет только наблюдаемые факты.

| Проект | Тип ядра / дизайн | Назначение (по документации) | ISA | AArch64: дословный статус | Реальное железо (документировано) | Совместимость приложений | Последний релиз | Последний коммит (default branch) | Сигналы зрелости |
|---|---|---|---|---|---|---|---|---|---|
| Redox | Микроядро; полная ОС (Orbital, relibc, RedoxFS, COSMIC apps) | Общего назначения (desktop/server) | x86_64, i586, aarch64, riscv64 | «ARM 64-bit (aarch64) with limitations»; «(ARM64 has limited support)» | x86 ноутбуки и ПК (hw-reports); RPi 3B+ (UART, 0.8.0); RPi 4 (экран входа, 2024); Amlogic S905W2 (UART, 2026); Pixel 3 и KEY2 LE (экран, 2025) | POSIX через relibc; портированы OpenSSH, Nginx, Servo и др. (новости) | 0.9.0 (тег 2024-09-07) | 2026-12-17 | Ежемесячные новости; CI для ARM64/RISC-V (Dec 2025); раздел «Recommended» в hw-reports пуст |
| Theseus | Новая структура ОС, «intralingual design» | Исследования; «high-end embedded or edge datacenter» | x86_64; aarch64 частично | «ongoing effort, but most of the core subsystems are complete» | x86: Intel NUC, Thinkpad, Supermicro | НЕ ПРОВЕРЕНО | релизов нет | 2024-09-22 | CI: build/clippy/QEMU tests (бейджи); статья OSDI'20 (не проверял здесь) |
| Asterinas | Framekernel; Linux ABI | Production-grade альтернатива Linux; приоритет 2026 — x86-64 VM/TDX | x86-64 (T1), ARM64/RISC-V/TDX (T2), LoongArch (T3) | «ARM 64 \| Tier 2»; 0.19: «QEMU's `virt` machine… minimal but usable» | Не документировано для ARM | 240+ syscalls Linux; Asterinas NixOS; Xorg (software GL) | v0.19.0 (2026-10-12) | 2026-12-18 | Tier-модель с CI на каждый PR для x86; бенчмарки; регулярные релизы (0.18.0 2026-06-03, 0.18.1 2026-08-18, 0.19.0) |
| Tock | Ядро + capsules (safe Rust) + процессы с MPU-изоляцией | Встраиваемые МК | Cortex-M, RISC-V (32), QEMU i486 | Cortex-A/AArch64 нет | Десятки плат (nRF52, STM32, RP2040/2350, LPC55, OpenTitan EarlGrey) | Приложения Tock (libtock) | 2.3.0 (2026-10-08) | 2026-12-17 | Стабильные мажорные релизы; out-of-tree OpenTitan/OpenSK |
| Hubris | Маленькое ядро с message-passing; драйверы в задачах; статическая конфигурация | «deeply-embedded systems with reliability requirements» | ARMv6-M/v7-M/v8-M; RISC-V (ABI описан) | Неприменимо (МК) | STM32F3/F4/G0/H7, LPC55S69, платы Oxide | Задачи Hubris, Idol IPC | firmware-теги oxide-rot-1-v1.43.0 (2026-12-15) | 2026-12-15 | Используется в SP серверов Oxide (блог 2025-12-11) |
| Hermit | Unikernel | Облако / HPC (unikernel) | x86_64, aarch64, riscv64 | Сборка `--arch aarch64`, QEMU `virt` | НЕ ПРОВЕРЕНО | Rust std; C/C++ через hermit-c | v0.13.2 (2026-03-13) | 2026-12-17 | Регулярные релизы |
| Kerla | Монолит, Linux ABI | Эксперимент | x86_64 | нет | QEMU, Firecracker | Linux-бинарники | — | 2026-02-23 | «no longer maintained» |
| Aero | Монолит, UNIX-like | Desktop-эксперимент | x86_64 (по описанию) | Не упомянут | Цель: «real hardware» | Порты Linux-ПО (DWM, mesa-demos, Alacritty на скриншоте) | — | 2025-04-07 | — |
| ArceOS | Модульная ОС / unikernel | Эксперимент | x86_64, riscv64, aarch64, loongarch64 | QEMU `virt`; пример `axplat-aarch64-raspi` | Инструкция сборки для RPi; отчёта о запуске нет | Rust/C приложения, smoltcp | — | 2026-04-29 | CI |
| rCore | Linux-совместимое учебное ядро | Обучение | x86_64, RISC-V, AArch64 | «AArch64(Tier 2): QEMU, Raspberry Pi 3B+» | RPi 3B+ (исторически) | Linux-совместимость | — | 2023-08-24 | «NO LONGER MAINTAINED» |
| Maestro | Unix-like, Linux-совместимое ядро | Лёгкая ОС | x86_64, x86 | «AArch64 \| 📅 Planned» | НЕ ПРОВЕРЕНО | ~30% syscalls Linux | — | 2026-12-03 | «Do not use it in production!» |
| Twizzler | Исследовательская (NVM, объекты) | Исследования | НЕИЗВЕСТНО | НЕИЗВЕСТНО | QEMU | НЕ ПРОВЕРЕНО | toolchain-релизы (2026-05) | 2026-12-08 | «not quite production ready» |
| moss | Async-ядро, Linux ABI | Эксперимент | только AArch64 | «Full support for AArch64» (в QEMU) | НЕ ПОДТВЕРЖДЕНО | 109 syscalls; userspace Arch Linux AArch64 | — | 2026-12-16 | 230+ тестов libkernel (самоотчёт) |
| Kestrel | Framekernel, Linux ABI | (не сформулировано) | x86-64, AArch64 | QEMU `virt` и OnePlus 6 | OnePlus 6 (самоотчёт) | BusyBox, LTP 93.6% на AArch64 (самоотчёт) | — | 2026-12-16 (pushed) | Один автор, проекту несколько месяцев: НЕИЗВЕСТНО |

### 3.3 Лестница смартфонных достижений (Q8)

| Уровень | Redox / Pixel 3 | Redox / BlackBerry KEY2 LE | Kestrel / OnePlus 6 |
|---|---|---|---|
| Тип железа | Коммерческий смартфон | Коммерческий смартфон | Коммерческий смартфон |
| Загрузка ядра | Да (B) | Да, нестабильно (B) | Да, 8 CPU (B) |
| Вывод на экран | Экран входа Orbital (фото); драйвер или firmware-framebuffer — НЕИЗВЕСТНО | Экран входа | Консоль на framebuffer загрузчика (`simple-framebuffer`); DRM-драйвера нет |
| Ввод | Нет («only the screen») | Нет (touch нет, клавиатура не работает) | Только физические кнопки (PMIC pwrkey, volume, alert slider); touch: later |
| Хранилище | НЕИЗВЕСТНО | Через разделы cache/system, прошитые с ПК | UFS только на чтение (кроме userdata) |
| USB | НЕИЗВЕСТНО | Нет (pcid удалён) | Только отладочная CDC-ACM консоль; USB stack: later |
| Wi-Fi / сотовая связь | НЕ НАЙДЕНО | НЕ НАЙДЕНО | Нет (modem: later) |
| Daily driver | Нет | Нет | Нет |

Вывод (F): ни один из трёх случаев не выходит за этап «kernel boot + вывод на экран/консоль». Сенсорный ввод, сотовая связь и управление питанием (suspend) не продемонстрированы нигде. Все три устройства на Qualcomm (KEY2 LE — по блогу и U-Boot Qualcomm; OnePlus 6 — SDM845 по Kestrel). Pixel 3 — SoC в этой сессии не проверял. **Для Google Tensor (Pixel 6 Pro) запусков Rust-ОС НЕ НАЙДЕНО.**

---

## 4. Smartphone search log (Q8)

Дата всех поисков: 2026-12-18.

| # | Где | Запрос / метод | Результат |
|---|---|---|---|
| 1 | GitLab API Redox (`projects/redox-os%2Fredox/issues?search=`) | `phone`, `smartphone`, `pinephone`, `android`, `pixel` | phone: 2 (в т.ч. #367 от 2015, closed); smartphone: 0; pinephone: 0; android: 6 (не о телефонах); pixel: 6 (не о телефонах) |
| 2 | redox-os.org/news | Скачаны 29 страниц (2024-10 … 2026-11, плюс release-0.9.0, development-priorities-2025-09, virtualized-redox) и grep по `aarch64, arm64, raspberry, pinephone, smartphone, phone, android, mobile, touchscreen, Pixel, BlackBerry, OnePlus, Qualcomm, U-Boot` | Нашлись Pixel 3 и KEY2 LE (2025-09-30) и «first attempt» (2025-12-31). Дальнейшей работы по телефонам нет |
| 3 | GitHub search API (репозитории) | `pinephone kernel language:Rust` → 0; `pinephone os language:Rust` → 0; `smartphone kernel language:Rust` → 2 (aginxos, tibet-trust-kernel); `android phone kernel language:Rust bare-metal` → 0; `sdm845 language:Rust` → 2 (sdm845-abootctl, **kestrel**); `pixel kernel aarch64 language:Rust` → 1 (aginxos); `mobile operating system language:Rust` → 14 (верхние результаты — не ядра или без доказательств загрузки) | 8-й запрос (`phone os aarch64 language:Rust`) отклонён: rate limit без авторизации |
| 4 | WebSearch | «Redox OS ARM64 Raspberry Pi news 2026» | Ссылки Phoronix (вторичные; не использованы как доказательство) |
| 5 | WebSearch | «Rust kernel boots PinePhone» | Ничего релевантного: Linux-ядра для PinePhone, NuttX (C) от lupyuen, тег Hackaday redox-os |
| 6 | WebSearch | «Rust operating system running on smartphone OnePlus 6 OR Pixel OR PinePhone 2026 -Linux» | Только Linux-дистрибутивы (postmarketOS, openSUSE Mobile); ничего нового |
| 7 | Asterinas: README и анонс 0.19 | Ручной просмотр | ARM только QEMU `virt` |
| 8 | Theseus, moss, ArceOS, Hermit, Maestro, Twizzler, Aero, Kerla: README | grep `phone, board, raspberry, aarch64` | Телефонов нет |

**Не охвачено (границы отрицательных выводов):** FOSDEM, RustConf и прочие программы конференций; Mastodon/Matrix Redox; merge requests GitLab Redox (смотрел только issues репозитория `redox-os/redox`); Codeberg, sourcehut; полнотекстовый code search GitHub (требует авторизации); вики и issues postmarketOS. Отсутствие других случаев доказано **только** в этом объёме поиска.

---

## 5. Unknowns / Gaps

| Q | Неизвестно | Почему | Чем закрыть |
|---|---|---|---|
| 8 | Как загружался Redox на Pixel 3 (U-Boot? UEFI?), есть ли код или ветка, какой драйвер дисплея | В новости одна фраза и фото | MR/ветки на gitlab.redox-os.org, Matrix, доклад Jeremy Soller на RustConf 2025 |
| 8 | Независимое подтверждение Kestrel на OnePlus 6 | Только самоотчёт автора; фото и видео нет | Воспроизвести `fastboot boot` на OnePlus 6 (G — требует проверки на устройстве) |
| 8 | Дата создания репозитория Kestrel, число коммитов, авторы | Исчерпан лимит GitHub API без авторизации | Повторить `api.github.com/repos/HackerShohag/kestrel` |
| 8 | Ответ мейнтейнеров в Redox issue #367 (2015) | GitLab notes API вернул 401 | Открыть issue в браузере |
| 7 | Tock в Ti50 (Google Security Chip) | Первичный источник не найден | Исходники ChromiumOS/Ti50, доклады Google |
| 7 | Hubris на LPC55S69 как RoT в продуктах Oxide | Только сниппет поиска | oxide.computer/blog, RFD Oxide |
| 7 | ISA Twizzler; unsafe/asm в Theseus, Hermit, ArceOS | В этой сессии не разбирал | Исходники `arch/`-каталогов |
| 7 | Где сосредоточен C (10.26%) в репозитории Asterinas | linguist не разбивает по каталогам | Разбор дерева через API |
| 7 | Реальное железо для moss и Asterinas ARM64 | В документации не указано | Issues проектов |
| 8 | Язык Zircon (Fuchsia) | Страница concepts/kernel его не указывает | Исходники fuchsia.googlesource.com/zircon/kernel (другой исследователь) |

---

## 6. Sources actually opened

| Источник | Тип | Дата/версия | Для |
|---|---|---|---|
| /Users/otabek/Documents/Projects/OperatingSystems/docs/MASTER_RESEARCH_PROMPT.md | Протокол | — | методика |
| https://gitlab.redox-os.org/redox-os/redox/-/raw/master/README.md | README | master 2026-12-18 | Q7 |
| https://gitlab.redox-os.org/redox-os/book/-/raw/master/src/hardware-support.md | Документация | master | Q7 |
| https://gitlab.redox-os.org/redox-os/book/-/raw/master/src/aarch64.md | Документация | master | Q7 |
| https://gitlab.redox-os.org/redox-os/book/-/raw/master/src/hw-reports.md | Документация | master | Q7 |
| https://gitlab.redox-os.org/redox-os/redox/-/raw/master/HARDWARE.md | Редирект-заглушка | — | Q7 |
| GitLab API: redox-os/kernel tree, commits; redox-os/redox tags, issues search; issue 367 | API | 2026-12-18 | Q7, Q8 |
| https://www.redox-os.org/news/ (индекс) и 29 страниц новостей: this-month-241031 … this-month-261130, release-0.9.0, development-priorities-2025-09, virtualized-redox | Новости проекта | 2024-10 – 2026-11 | Q7, Q8 |
| https://www.redox-os.org/news/this-week-in-redox-6/ | Новости проекта | 2015-11-07 | Q8 |
| https://www.redox-os.org/img/hardware/google-pixel3.jpg ; https://github.com/redox-os/assets/raw/master/fun/mobile.jpg | Изображения (просмотрены) | — | Q8 |
| https://blog.paulsajna.com/redox-in-your-pocket/ | Блог автора порта | 2025-09-21 | Q8 |
| https://hackaday.com/2025/09/24/who-wants-a-rusty-old-smartphone/ | Вторичный (СМИ) | 2025-09-24 | Q8 |
| https://github.com/theseus-os/Theseus (README) | README | theseus_main | Q7 |
| https://github.com/asterinas/asterinas (README); raw kernel/src/lib.rs | README, код | main 2026-12-18 | Q7 |
| https://asterinas.github.io/2026/10/13/announcing-asterinas-0.19.0.html | Анонс релиза | 2026-10-13 | Q7 |
| https://github.com/tock/tock (README); boards/README.md; capsules/core и capsules/extra src/lib.rs | README, код | master | Q7 |
| https://raw.githubusercontent.com/oxidecomputer/hubris/master/README.mkdn | README | master | Q7 |
| https://hubris.oxide.computer/ ; https://hubris.oxide.computer/reference/ | Официальная документация | снято 2026-12-18 | Q7 |
| https://oxide.computer/blog/cosmo-sp ; https://oxide.computer/blog/hubris-and-humility | Блог вендора | 2025-12-11; 2021-11-30 | Q7 |
| README: hermit-os/kernel, nuta/kerla, Andy-Python-Programmer/aero, arceos-org/arceos, rcore-os/rCore, maestro-os/maestro, twizzler-operating-system/twizzler (+ doc/src/BUILD.md), hexagonal-sun/moss-kernel | README | default branches 2026-12-18 | Q7 |
| https://github.com/HackerShohag/kestrel: README.md, Documentation/driver-status.md, Documentation/arch/arm64/oneplus-enchilada.md, COPYING | README, документация | main, 2026-12 | Q7, Q8 |
| https://github.com/yinnho/aginxos (README) | README | 2026-09 | Q8 (смежное) |
| GitHub REST API: /repos, /commits, /releases, /languages для 13 репозиториев; /search/repositories (7 успешных запросов) | API | 2026-12-18 ~18:58–19:01 UTC | Q7, Q8 |
| https://fuchsia.dev/fuchsia-src/concepts/kernel | Документация | без даты | Q8 (смежное) |
| WebSearch: «Ti50 firmware Tock OS…», «Oxide Computer Hubris service processor…», плюс поиски из §4 | Поиск (только для поиска зацепок) | 2026-12-18 | Q7, Q8 |
