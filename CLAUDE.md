# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project overview

Remote-target project: code is written on this PC and runs on a microcontroller, not locally.

- **MCU board:** Blues **Swan R5** (Feather form factor, STM32L4R5ZI), running **CircuitPython 10.x** (`boot_out.txt` reports Board ID `swan_r5`).
- **Carrier:** Blues **Notecarrier F**, with the Swan plugged into its Feather headers.
- **Connectivity:** Blues **Notecard, LTE + WiFi** variant, in the Notecarrier F's M.2 slot. The Swan talks to the Notecard over the Feather I2C bus (`board.I2C()`, Notecard default address `0x17`). The Notecard handles cellular/WiFi and syncs with Notehub.

## Device filesystem (CIRCUITPY drive)

The board mounts as a USB drive at **`D:\`** (`/d/` from the Bash tool). It is the deploy target:

- `D:\code.py`: the entry point. CircuitPython **auto-reloads and restarts it whenever any file on the drive is written**, so saving a file deploys it. There is no build step.
- `D:\lib\`: third-party libraries (`.mpy` or `.py`). It holds the `notecard` package from Blues' `note-python` (v2.5.1, copied in by hand; see `device/README.md`). Adafruit bundle libraries go here too, and `circup` can install them (it is not installed on this PC yet).
- `D:\settings.toml`: environment variables read with `os.getenv()`. **Secrets live only here** (Notehub product UID, WiFi SSID/password). It is git-ignored, and `settings.toml.example` in the repo has placeholders. The keys are `NOTEHUB_PRODUCT_UID` (required), `POLL_INTERVAL_S`, `SAMPLES_PER_BATCH`, `SENSOR_SETTLE_MS`, `HUB_OUTBOUND_MIN`, `WIFI_SSID` and `WIFI_PASSWORD`.
- `D:\boot_out.txt`: firmware version and board ID. Read-only, written by the board.

Every write to `D:` restarts the program. When you change several files, write the libraries first and `code.py` last, or expect several restarts. The drive can be lost if the board resets or is unplugged in the middle of a write. Keep the source of truth in this repo and copy it to `D:`.

## Power switching (read before developing)

The Notecarrier F `FEATHER_EN` DIP switch selects how the program sleeps:

- **`ON` (development and deploy):** the Swan stays powered; the drive and serial console stay available.
- **`N_ATTN` (field):** the Notecard cuts Swan power between samples (`card.attn` sleep). The `D:` drive and the console **disappear** while it sleeps. Move the switch back to `ON` before deploying.

The partial batch is kept on the Notecard as the `card.attn` payload (`device/power.py`). `alarm` light sleep does not return on this board, so use `time.sleep`.

## Running and debugging

- **Serial console / REPL:** USB serial on **COM5** or **COM3** (Blues VID `30A4`; the number has changed between sessions, so check it), 115200 baud. `print()` output and tracebacks appear here. Ctrl-C breaks into the REPL, and Ctrl-D soft-reboots and reruns `code.py`. Connect with PuTTY (installed), or with `python -m serial.tools.miniterm COM5 115200` if pyserial is installed.
- **Host tests:** the pure-logic modules (`stats`, `geo`, `batching`, `config`, `reporter`, `power`, `sensor_sim`, `position_sim`, `turbidity`) are unit-tested on the PC under CPython: `python -m unittest discover -s tests -v` from the repo root. Hardware-only modules (`board`, `notecard`, `digitalio`, and others) exist only on the device, so `code.py` is verified by deploying it and reading the serial console.
- CircuitPython is a subset of CPython, and host tests will not catch the gaps. For example, `math.hypot` does not exist (use `math.sqrt(x*x + y*y)`). Many stdlib modules are missing (no `threading`, and `asyncio` exists only as the `asyncio` library from the bundle), and RAM is limited. Floats are single precision, so keep accumulators small. Prefer `.mpy` libraries and avoid large allocations.
- To drive the REPL without pyserial, use .NET `System.IO.Ports.SerialPort` from PowerShell on that port. A blank line must end any `for` block you type.

## Repository layout and workflow

- The repo has no commits yet. The repo is the source of truth: `device/` mirrors the root of `D:\` and `tests/` holds the host tests.
- **Deploy:** copy the modules to the drive with `code.py` last, so the board restarts once: `cd device && for f in stats geo batching config power sensor_sim position_sim reporter turbidity sensor_turbidity; do cp $f.py /d/; done && cp turbidity_cal.json /d/ && cp code.py /d/code.py && sync`. If the board was left in the REPL, press Ctrl-D (it does not rerun `code.py` on its own).
- **Sensor source interface:** a sensor is any object with string attributes `sensor_type`, `make`, `model` and a `read() -> float` method (documented in `device/sensor_sim.py`; shared check in `tests/sensor_contract.py`). To swap in an ADC sensor, add `device/sensor_adc.py` wrapping `analogio.AnalogIn(board.A0)` (scale `.value` 0-65535 to engineering units in `read()`) and change the one `SimSensor()` line in `code.py`. Batching, statistics and reporting stay unchanged, and the Note carries the new identity. A sensor may also declare a calibrated quantity (`calibrated_field`, `calibration_source`, `calibrate(raw)`); `device/sensor_turbidity.py` (Seeed 101020752 on A2, NTU via `turbidity_cal.json`) is the example, and its Notes gain `ntu_mean`, `ntu_std` and `ntu_cal`.
- **WiFi only:** `reporter.setup()` sends `card.transport` with `method: "wifi"` on every boot, and the Notecard keeps it. To enable LTE later, change the transport (for example `{"req":"card.transport","method":"-"}` for the default) and remove that request from `reporter.py`.
- **OpenSpec** (`openspec/`, schema `spec-driven`) drives change planning. Use the `/opsx:propose`, `/opsx:apply`, `/opsx:archive`, `/opsx:explore` and `/opsx:sync` commands (skills in `.claude/skills/openspec-*`). Specs go in `openspec/specs/`, and in-flight changes go in `openspec/changes/`.
- A `.codegraph/` index exists. Per the global instructions, use `codegraph explore` before grep once there is code to index.
