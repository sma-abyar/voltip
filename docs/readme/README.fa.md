# پشتیبانی از TinyASR در ولتیپ

[ولتیپ](https://github.com/sunerpy/voltip) را **sunerpy و مشارکت‌کنندگان پروژه** ساخته‌اند. کلید میان‌بر، ضبط صدا و نوشتن متن در برنامه‌ای که باز کرده‌اید از امکانات خود ولتیپ‌اند. ما در این فورک، موتور [TinyASR](https://github.com/dkaraush/tinyasr) را به نسخهٔ دسکتاپ وصل کرده‌ایم تا بتوانید مدل دلخواهتان را از روی کامپیوتر یا با لینک به برنامه اضافه کنید.

[نسخهٔ اصلی ولتیپ](https://github.com/sunerpy/voltip/releases) · [دانلود فورک با TinyASR](https://github.com/sma-abyar/voltip/releases/latest) · [مدل‌ها و زبان‌ها](https://sma-abyar.github.io/voltip/models/) · [بنچمارک‌ها](https://sma-abyar.github.io/voltip/benchmarks/) · [English](../../README.md) · [简体中文](./README.zh-CN.md)

## کدام مدل را انتخاب کنم؟

برای دیکتهٔ فارسی همراه با واژه‌های انگلیسی، از **TinyASR Persian / English** شروع کنید. حجم مدل فشرده ۲۸٫۷ مِبی‌بایت است. برنامه برای تشخیص مکث‌ها فایل Silero VAD را هم لازم دارد. برای فارسی می‌توانید [شنوا ریزه ۱٫۵](https://huggingface.co/Reza2kn/Shenava-Rizeh-v1.5) و [۱٫۶](https://huggingface.co/Reza2kn/Shenava-Rizeh-v1.6) را هم با صدای خودتان امتحان کنید.

ولتیپ از قبل مدل‌هایی مثل Qwen3-ASR، SenseVoice و Paraformer را اجرا می‌کند. در TinyASR هم زبان به فایل مدل بستگی دارد. برای مثال، در [فهرست مدل‌های سازنده](https://github.com/dkaraush/tinyasr/tree/70ba462fabf7683f1da0252f8223a94396aca4f6/models) فایل `ar.tzf.gz` برای عربی، `fr-de.tzf.gz` برای فرانسوی و آلمانی و `tr-az.tzf.gz` برای ترکی و آذربایجانی است. سازگاری تک‌تک فایل‌ها را در این فورک آزمایش نکرده‌ایم.

## چطور مدل را اضافه کنم؟

1. [بستهٔ این فورک](https://github.com/sma-abyar/voltip/releases/latest) را برای ویندوز یا لینوکس x64 یا مک با پردازندهٔ اپل بگیرید. فایل‌ها امضای تأییدشدهٔ ناشر ندارند. هش فایل را با `SHA256SUMS.txt` همان انتشار تطبیق دهید. مدل‌ها جداگانه نصب می‌شوند.
2. در **Speech models** مدل آماده را انتخاب کنید. اگر در فهرست نیست، **Add a model** را بزنید و لینک فایل در گیت‌هاب یا هاگینگ‌فیس یا مسیر فایل محلی `.tzf` یا `.tzf.gz` را وارد کنید.
3. **Check** را بزنید. فایل‌ها و مجوز مدل را ببینید، نصب کنید و همان مدل را برای تشخیص گفتار انتخاب کنید. اگر تشخیص مکث کار نکرد، وجود فایل سازگار Silero VAD را بررسی کنید.
4. برای دیکتهٔ آفلاین، پردازش ابری متن و سرویس‌های جایگزین ابری را خاموش کنید. در یک ویرایشگر کلیک کنید و با میان‌بر نمایش‌داده‌شده در برنامه یک جمله بگویید.

## آزمون کوتاه روی ویندوز

پنج مدل را با همان ۶ قطعهٔ فارسی و ۳ قطعهٔ انگلیسی FLEURS، با دو رشتهٔ پردازنده، در حالت رونویسی فایل مقایسه کردیم. نرخ خطای واژه (WER) و نویسه (CER) هرچه کمتر باشد بهتر است.

| مدل | WER فارسی | CER فارسی | WER انگلیسی | CER انگلیسی |
| --- | ---: | ---: | ---: | ---: |
| TinyASR en-fa | 7.69% | 1.28% | 8.22% | 3.72% |
| Shenava Rizeh 1.5 | 4.90% | 0.92% | 9.59% | 4.02% |
| Shenava Rizeh 1.6 | 5.59% | 1.47% | 8.22% | 3.41% |
| TinyASR fa | 4.20% | 0.73% | 19.18% | 10.84% |
| Lombalo | 6.29% | 2.02% | 9.59% | 4.02% |

در این نمونهٔ کوچک، مدل `fa` در فارسی کمترین خطای واژه را داشت، ولی در انگلیسی بیشتر از بقیه خطا کرد. برای انتخاب مدل، چند جمله از متن‌هایی را که معمولاً می‌نویسید امتحان کنید. این نتایج مربوط به یک نسخهٔ آزمایشی‌اند و به همهٔ صداها یا حالت زنده تعمیم پیدا نمی‌کنند. [روش محاسبه و داده‌های عددی](https://sma-abyar.github.io/voltip/#local)

ولتیپ با [مجوز AGPL](../../LICENSE) و TinyASR با [مجوز GPL](https://github.com/dkaraush/tinyasr/blob/70ba462fabf7683f1da0252f8223a94396aca4f6/LICENSE) منتشر شده‌اند. مجوز هر مدل را در صفحهٔ سازنده‌اش ببینید. راهنمای عمومی ولتیپ در ادامه آمده است. نشان‌های وضعیت، ویدئو و لینک‌های رسمی به پروژهٔ اصلی مربوط‌اند.

---

<div align="center">

<img src="../../apps/desktop/src-tauri/icons/128x128.png" alt="Voltip" width="96" />

## Voltip

### یک کلید میان‌بر را نگه دار، صحبت کن، رها کن: رونویسی هم‌زمان در محل نشانگر تایپ می‌شود.

[![CI](https://github.com/sunerpy/voltip/actions/workflows/ci.yml/badge.svg)](https://github.com/sunerpy/voltip/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/sunerpy/voltip)](https://github.com/sunerpy/voltip/releases)
[![codecov](https://codecov.io/gh/sunerpy/voltip/branch/main/graph/badge.svg)](https://codecov.io/gh/sunerpy/voltip)
[![License](https://img.shields.io/badge/license-AGPL--3.0--or--later-blue)](../../LICENSE)

[وب‌سایت](https://voltip.firlab.app) · [امتحان آنلاین](https://voltip.firlab.app/guide/try) · [ویدئو](#ویدئو) · [ویژگی‌ها](#ویژگی‌ها) · [نصب](#نصب) · [شروع سریع](#شروع-سریع) · [حریم خصوصی](#حریم-خصوصی) · [ساخت از منبع](#ساخت-از-منبع) · [مستندات](#مستندات) · [انجمن](#انجمن)

[English](../../README.md) · [简体中文](./README.zh-CN.md) · [**فارسی**](./README.fa.md)

</div>

---

در ولتیپ می‌توانید با یک میان‌بر در ویرایشگر، ایمیل یا پیام‌رسان خودتان بنویسید. تشخیص گفتار روی کامپیوتر یا با سرویس ابری انجام می‌شود. در صورت تمایل می‌توانید متن را پیش از درج ویرایش یا ترجمه کنید. نسخهٔ اندروید پروژهٔ اصلی هم مستقل کار می‌کند و هم می‌تواند میکروفون و صفحه‌کلید کامپیوتر باشد.

![صفحه اصلی Voltip: کارت دیکته با میان‌بر، تشخیص و polish با میکروفون، زمان صرفه‌جویی‌شده و نتایج اخیر؛ همچنین relay، گوشی‌های جفت‌شده و مصرف امروز سرویس داخلی در نوار کناری](../site/public/screens/home-en-light.webp)

## ویدئو

آموزش Voltip در ۲ دقیقه و ۵۰ ثانیه: نصب، اولین دیکته، AI polish، ویرایش صوتی، تشخیص روی کامپیوتر، دیکشنری و تاریخچه. با نسخه 0.1.3 ضبط شده؛ [نسخه چینی](./README.zh-CN.md#视频) در README چینی قرار دارد.

https://github.com/user-attachments/assets/858ba275-ef2b-4864-ad8c-f189f354d6a9

## ویژگی‌ها

- Push-to-talk با کلید میان‌بر جهانی (`Ctrl+Alt+Space` به‌صورت پیش‌فرض) یا یک کلید مثل Right Ctrl یا دکمه کناری ماوس: نگه دار و حرف بزن، برای شروع و توقف دوباره فشار بده، یا با یک ضربه یک ضبط طولانی را قفل کن. یک کپسول شناور قدرت ورودی، متن زنده و نتیجه را نشان می‌دهد.
- تشخیص گفتار از ارائه‌دهنده ابری یا روی دستگاه. ابری: OpenAI، Groq، xAI Grok، Mistral AI، SiliconFlow، Alibaba Cloud Model Studio، Volcengine Doubao Speech، Tencent Cloud، iFlytek، Baidu AI Cloud، StepFun، Zhipu GLM، Xiaomi MiMo یا هر endpoint سازگار با OpenAI؛ Model Studio، Doubao Speech، Tencent Cloud، iFlytek، Baidu و StepFun هنگام صحبت هم می‌توانند تشخیص دهند. روی دستگاه: TinyASR en-fa (مدل استریمینگ ۳۲ مگابایتی، فارسی و انگلیسی) و Shenava Rizeh روی CPU، Qwen3-ASR 0.6B / 1.7B و MedASR گوگل برای دیکته پزشکی انگلیسی از طریق transcribe.cpp، SenseVoice و Paraformer از طریق sherpa-onnx. Qwen3-ASR در صورت وجود GPU روی GPU اجرا می‌شود (Vulkan در Windows و Linux، آزمایش‌شده روی کارت‌های NVIDIA؛ Metal در macOS) و در غیر این صورت روی CPU. MedASR پس از پذیرش شرایط HAI-DEF گوگل دانلود می‌شود و فقط برای دیکته خودت استفاده می‌شود.
- رونویسی هم‌زمان هنگام صحبت: کپسول شناور کلمات زنده را نشان می‌دهد و خروجی می‌تواند یک‌جا، جمله‌به‌جمله یا مستقیم از stream تایپ شود. TinyASR به‌صورت آفلاین روی CPU برای فارسی و انگلیسی stream می‌کند؛ یک مدل Zipformer 169 مگابایتی پیش‌نمایش چینی و انگلیسی را نشان می‌دهد و مدل‌های realtime ابری و سرویس داخلی هم متن زنده را نمایش می‌دهند.
- تمیزکاری با LLM (OpenAI، Groq، Google AI Studio، xAI Grok، Mistral AI، SiliconFlow، Alibaba Cloud Model Studio، DeepSeek، Kimi، Zhipu GLM، Volcengine Ark، Tencent Hunyuan، Xiaomi MiMo، OpenRouter، Ollama محلی یا هر endpoint سازگار با OpenAI)، دیکشنری شخصی برای اصلاح کلماتی که تشخیص‌دهنده مدام اشتباه می‌شنود، قواعد جایگزینی literal و regex، و یکسان‌سازی چینی ساده / سنتی.
- ویرایش صوتی: متن را انتخاب کن، `Ctrl+Alt+E` را نگه دار و بگو «رسمی‌ترش کن» یا «به انگلیسی ترجمه کن»؛ بازنویسی جای انتخاب را می‌گیرد.
- صحنه‌ها (Scenes): اپلیکیشنی که هنگام شروع در فوکس است، سبک polish، حالت خروجی، زبان و دستورالعمل‌های اضافی آن ضبط را انتخاب می‌کند.
- ضبط‌های طولانی: میکروفون، صدای پخش‌شده کامپیوتر یا هر دو را با حذف echo بلندگو تا دو ساعت در یک ضبط ضبط کن. ضبط هنگام صحبت بخش‌بخش رونویسی می‌شود تا متن کمی بعد از توقف آماده باشد. در تاریخچه، یک preset هوش مصنوعی متن طولانی را بخش‌بخش پردازش می‌کند (چینی ⇄ انگلیسی ترجمه می‌دهد، Key points خلاصه) و ضبط به‌صورت زیرنویس SRT یا متن ساده export می‌شود.
- گوشی به‌عنوان میکروفون و کیبورد: یک گوشی Android را با QR یا کد ۶ رقمی جفت کن. روی گوشی نگه دار و حرف بزن (صدا به‌صورت end-to-end رمزنگاری و با Opus فشرده می‌شود)، یا تایپ کن یا clipboard را بفرست؛ متن در محل نشانگر کامپیوتر ظاهر می‌شود. کامپیوتر می‌تواند جفت‌شدن را برای گوشی بعدی باز نگه دارد.
- گوشی به‌تنهایی: وقتی کامپیوتری آنلاین نیست، گوشی خودش گفتار را تشخیص و تمیز می‌کند و متن را کپی می‌کند. ارائه‌دهندگان گفتار و AI، presetها، دیکشنری، قواعد، صحنه‌ها و تاریخچه خودش را دارد: همه امکانات به‌جز مدل‌های محلی. تاریخچه و تنظیمات کامپیوتر جفت‌شده برای خواندن به گوشی sync می‌شود و آنچه گوشی به‌تنهایی تشخیص داده به‌صورت کپی به کامپیوتر می‌رود.

## نصب

> دستورهای زیر نسخهٔ اصلی را نصب می‌کنند. برای استفاده از TinyASR، [بستهٔ این فورک](https://github.com/sma-abyar/voltip/releases/latest) را بگیرید.

### یک خط دستور

Windows 10/11، در PowerShell:

```powershell
irm https://raw.githubusercontent.com/sunerpy/voltip/main/scripts/install.ps1 | iex
```

Linux (x86_64) و macOS (Apple silicon یا Intel)، در ترمینال:

```bash
curl -fsSL https://raw.githubusercontent.com/sunerpy/voltip/main/scripts/install.sh | sh
```

اسکریپت‌ها بسته مناسب کامپیوتر را انتخاب می‌کنند، آن را همراه `SHA256SUMS` همان release دانلود می‌کنند و تا زمانی که checksum تطابق نداشته باشد چیزی نصب نمی‌کنند:

- Windows: نصب‌کننده per-user، بی‌صدا اجرا می‌شود (بدون درخواست دسترسی administrator)؛ Voltip بعد از اتمام شروع می‌شود.
- Linux: فایل `.deb` از طریق `apt` در صورت وجود (رمز عبور می‌پرسد)، در غیر این صورت AppImage در `~/.local/bin` با ورودی منوی برنامه‌ها.
- macOS: dmg مناسب پردازنده Mac، به‌صورت خودکار تشخیص داده می‌شود (حتی از ترمینال Rosetta)؛ اپ در `/Applications` یا در صورت عدم دسترسی نوشتن در `~/Applications` قرار می‌گیرد. با این روش بدون هشدار Gatekeeper باز می‌شود.

گزینه‌ها بعد از pipe به `sh` داده می‌شوند: `curl -fsSL … | VOLTIP_VERSION=0.0.4 sh` نسخه مشخص را نصب می‌کند، `VOLTIP_PACKAGE=appimage` در سیستم مبتنی بر Debian از AppImage استفاده می‌کند و `VOLTIP_INSTALL_DIR` محل AppImage یا اپ Mac را تغییر می‌دهد. در PowerShell ابتدا `$env:VOLTIP_VERSION = "0.0.4"` را اجرا کن. دستورها اسکریپت‌ها را از `main` می‌خوانند؛ برای استفاده از نسخه همراه یک release، tag آن (مثلاً `v0.0.4`) را جای `main` بگذار.

### بسته‌ها

هر [release](https://github.com/sunerpy/voltip/releases) شامل بسته‌ها، `SHA256SUMS` و build attestationهاست:

| پلتفرم | بسته | توضیحات |
|---|---|---|
| Windows 10/11 x64 | `*_x64-setup.exe` (نصب‌کننده per-user)، `*_x64-portable.zip` (استخراج و اجرای `voltip-desktop.exe`؛ DLLهای کنارش را نگه دار) | هنوز code-sign نشده: SmartScreen در اولین اجرا هشدار می‌دهد. |
| Linux x64 | `.deb`، `.AppImage` | ساخته‌شده روی Ubuntu 22.04، نیازمند glibc 2.34 یا جدیدتر؛ `.deb` به `libwebkit2gtk-4.1-0`، `libvulkan1` و یک BLAS (`libblas3`، از 0.0.5) وابسته است و AppImage به FUSE 2 (`libfuse2`). X11 و Wayland. |
| سرور Linux x64 | `voltip-server-*-linux-x64.tar.gz` | سرویس گفتار محلی برای سرور بدون دسکتاپ (پایین‌تر)؛ `install.sh --server` بدون root نصب می‌کند. |
| macOS 11+ (Apple silicon) | .dmg | M1 یا جدیدتر |
| macOS 11+ (Intel) | .dmg | Macهای Intel |
| Android 8.0+ (64-bit Arm) | `Voltip_*_android_arm64.apk` | روی گوشی باز کن تا نصب شود. `.aab` بسته Google Play است. از 0.0.50 کنترل‌های بومی Android در صفحات اپ استفاده می‌شود؛ روی 0.0.49 و قدیمی‌تر نصب می‌شود و جفت‌شدن، تنظیمات و تاریخچه را حفظ می‌کند. |

بسته‌های Mac شامل `*_aarch64.dmg` (Apple silicon) و `*_x64.dmg` (Intel) هستند که با گواهی self-signed خود پروژه امضا شده‌اند و notarized نیستند. روی Mac، dmg را باز کن و Voltip را به Applications بکش. اجرای اول به‌دلیل notarized نبودن مسدود می‌شود: در macOS 15 و جدیدتر به System Settings → Privacy & Security برو و Open Anyway را بزن؛ در macOS 11 تا 14 روی Voltip در Applications کلیک‌راست (Control-click) کن و Open را انتخاب کن. در ترمینال، `xattr -dr com.apple.quarantine /Applications/Voltip.app` همان کار را می‌کند. به‌روزرسانی‌ها از داخل اپ نصب می‌شوند و مجوزهای میکروفون و Accessibility را حفظ می‌کنند. تحویل keychain پس از نصب در 0.0.15 و 0.0.16 کار نکرد؛ بنابراین 0.0.16 هنگام نصب اولین release دارای اصلاح pre-install، برای هر آیتم keychain یک بار سؤال می‌کند. به‌روزرسانی درون‌اپی بین دو release اصلاح‌شده نمی‌پرسد. اگر دیکته کار نکرد، Voltip را در Accessibility و Microphone خاموش و دوباره روشن کن.

بسته‌های release یک سرویس پیش‌فرض تشخیص و تمیزکاری دارند، بنابراین دیکته قبل از هر تنظیمی کار می‌کند. هر زمان می‌توانی به ارائه‌دهنده دیگر یا مدل روی دستگاه سوییچ کنی.

برای بررسی خودت دانلود، آن را با خط مربوطه در `SHA256SUMS` مقایسه کن (`sha256sum` یا `shasum -a 256` در Mac) و محل build را بررسی کن:

```bash
gh attestation verify Voltip_0.0.4_amd64.deb --repo sunerpy/voltip \
  --signer-workflow sunerpy/voltip/.github/workflows/release-candidate.yml
```

## شروع سریع

1. Voltip را شروع کن. صفحه خانه باز می‌شود و با سرویس پیش‌فرض آماده دیکته است. مجوز ناموجود (میکروفون و در macOS دسترسی Accessibility) همان‌جا با دکمه اعطا نمایش داده می‌شود؛ Settings → General → Setup guide میان‌بر، موتور و یک تست ضبط را راهنمایی می‌کند.
2. نشانگر را در هر فیلد متنی بگذار، `Ctrl+Alt+Space` را نگه دار، صحبت کن، رها کن.
3. در جلسه خالص Wayland میان‌بر جهانی وجود ندارد. یک میان‌بر compositor به `voltip-desktop --toggle` وصل کن (و برای ویرایش صوتی `--edit-toggle`).

<p align="center">
  <img src="./media/voltip-dictation-en.webp" width="720" alt="یک ویرایشگر یادداشت با نشانگر داخل آن: نگه داشتن Ctrl+Alt+Space کپسول Voltip را می‌آورد که گوش می‌دهد، رونویسی و polish می‌کند و جمله گفته‌شده در محل نشانگر ظاهر می‌شود" />
</p>

در بخش Speech models می‌توانید برای هر زبان مدل مناسب را انتخاب کنید. برای استفادهٔ آفلاین، مدل را از قبل نصب کنید و پردازش ابری را خاموش کنید.

باینری یک خط فرمان headless هم دارد که برای اسکریپت‌ها و سرورها مناسب است:

```bash
voltip-desktop --list-models                      # کتابخانه مدل‌ها و نصب‌شده‌ها
voltip-desktop --download-model qwen3-asr-0.6b    # قابل ادامه و با بررسی sha256
voltip-desktop --transcribe-file sample.wav --json
voltip-desktop --list-compute                     # threadهای CPU و GPUهای موجود
```

برنامه‌های دیگر روی کامپیوتر، مثل دیکته Paseo از گوشی، می‌توانند از طریق یک `/v1/audio/transcriptions` سازگار با OpenAI از تشخیص، دیکشنری و presetهای Voltip استفاده کنند: در اپ Settings → Local service را روشن کن یا `voltip-server` را روی سرور Linux بدون دسکتاپ اجرا کن (`curl -fsSL https://raw.githubusercontent.com/sunerpy/voltip/main/scripts/install.sh | sh -s -- --server`). فقط به همین کامپیوتر گوش می‌دهد و هر درخواست توکن دارد؛ [Local service](https://voltip.firlab.app/recognition/service) را ببین.

تشخیص همچنین می‌تواند روی سرور Linux خودت با GPU NVIDIA اجرا شود: یک دستور vLLM با Qwen3-ASR پشت یک gateway با بررسی access token و محدودیت درخواست مستقر می‌کند، با HTTPS برای دامنه، و Voltip آن را به‌عنوان custom endpoint استفاده می‌کند (`curl -fsSL https://raw.githubusercontent.com/sunerpy/voltip/main/deploy/selfhost/install.sh | sudo sh -s -- --domain asr.example.com --install-deps`؛ جزئیات در [Self-hosted recognition](https://voltip.firlab.app/recognition/self-host)).

## حریم خصوصی

صدا فقط به سرویس تشخیص انتخابی تو می‌رود، یا وقتی از مدل روی دستگاه استفاده می‌کنی هیچ‌جا نمی‌رود؛ صفحه موتور و صفحه خانه می‌گویند کدام است. کلیدهای ارائه‌دهنده در keychain سیستم‌عامل (Windows Credential Manager، macOS Keychain، Secret Service در Linux) ذخیره می‌شوند و بعد از ذخیره دیگر نمایش داده نمی‌شوند. تاریخچه روی کامپیوتر می‌ماند و می‌تواند محدود یا خاموش شود.

گوشی و کامپیوتر با handshake Noise XX و کد ایمنی که در هر دو صفحه مقایسه می‌کنی جفت می‌شوند. از طریق یک relay متصل می‌شوند که ترافیک را end-to-end رمزنگاری‌شده جلو می‌برد؛ relay نه صدا و نه متن را نمی‌بیند. بعد از قطع شبکه خودشان دوباره وصل می‌شوند. [docs/threat-model.md](../threat-model.md) فهرست می‌کند که این محافظت در برابر چه چیزی است.

## ساخت از منبع

به Rust (نسخه پین‌شده در `rust-toolchain.toml`)، Node 22 با pnpm 9، `cmake` و در Linux بسته‌های سیستمی Tauri (`libwebkit2gtk-4.1-dev`، `libgtk-3-dev`، `libasound2-dev`، فهرست کامل در `.github/workflows/ci.yml`) نیاز داری.

```bash
pnpm install --frozen-lockfile
make desktop-dev      # اجرای اپ دسکتاپ با hot reload
make verify           # همه بررسی‌های CI: فرمت، lint، تست، coverage، مجوزها
make help             # بقیه موارد

# بسته‌ها. بدون سرویس پیش‌فرض (پایین‌تر) اسکریپت‌ها متوقف می‌شوند مگر اینکه بگویی:
VOLTIP_ALLOW_NO_BUILTIN_ENGINES=1 make linux-x64     # .deb، .rpm و .AppImage در dist/linux-x64
VOLTIP_ALLOW_NO_BUILTIN_ENGINES=1 make windows-x64   # نصب‌کننده و zip پرتابل، cross-build از Linux
```

هر دو اسکریپت بسته‌سازی backend Vulkan را build می‌کنند. Vulkan SDK پین‌شده (و برای Windows، loader خنثی `vulkan-1.dll`) را در `~/.cache/voltip-vulkan` دانلود و SHA-256 آن را بررسی می‌کنند.

build از منبع سرویس پیش‌فرض ندارد: در اپ یک ارائه‌دهنده یا مدل روی دستگاه انتخاب کن. برای baking پیش‌فرض‌های خودت، `.env.build.example` را به `.env.build` کپی و پر کن؛ اسکریپت‌های build آن را می‌خوانند و `.github/README-secrets.md` هر مقدار را توضیح می‌دهد.

هر بسته `THIRD-PARTY-NOTICES.txt` دارد: مجوز crateهای Rust، بسته‌های فرانت‌اند، فونت‌ها و کتابخانه‌های بومی (sherpa-onnx، ONNX Runtime، transcribe.cpp با کد ggml، miniz و Silero VAD، Vulkan loader) که در آن هستند. `scripts/release/third-party-notices.py` آن را می‌نویسد؛ اسکریپت‌های بسته برای این کار به `cargo-about` نیاز دارند (`cargo install cargo-about --locked --features cli`).

## مستندات

راهنمای کاربر در [voltip.firlab.app](https://voltip.firlab.app) به انگلیسی و [چینی](https://voltip.firlab.app/zh/) است؛ صفحات آن در [docs/site](../site/README.md) قرار دارند.

اسناد طراحی به چینی هستند:

- [docs/architecture.md](../architecture.md): هسته Rust، دو پوسته Tauri و نحوه ارتباطشان.
- [docs/dictation.md](../dictation.md): خط لوله دیکته، موتورها، مدل‌ها، میان‌برها و تزریق متن.
- [docs/pairing.md](../pairing.md)، [docs/protocol.md](../protocol.md) و [docs/threat-model.md](../threat-model.md): جفت‌شدن و کانال رمزنگاری‌شده.
- [docs/frontend.md](../frontend.md): رابط کاربری و قرارداد IPC.
- [docs/runbook.md](../runbook.md): build، بسته‌بندی، relay و releaseها.
- [docs/feedback.md](../feedback.md): بازخورد داخل اپ چه می‌فرستد و endpoint پشت آن.
- [docs/acceptance.md](../acceptance.md): هر ویژگی به کد و تست‌هایش نگاشت شده است.

## انجمن

- Telegram: [گروه Voltip](https://t.me/+gUetkPz35KgwNDg1)
- WeChat: گروه Voltip و Official Account «六月水蓝». کد گروه هفت روز اعتبار دارد و هر هفته عوض می‌شود؛ اگر WeChat گفت منقضی شده، Official Account را دنبال کن یا به گروه Telegram بپیوند.

| گروه Telegram | گروه WeChat | Official Account «六月水蓝» |
| :---: | :---: | :---: |
| <img src="../site/public/community/telegram-group.png" width="180" alt="کد QR گروه Telegram موضوع Voltip" /> | <img src="../site/public/community/wechat-group.png" width="180" alt="کد QR گروه WeChat موضوع Voltip" /> | <img src="../site/public/community/wechat-official-account.jpg" width="180" alt="کد QR Official Account در WeChat: 六月水蓝" /> |

مشکل را در [GitHub issues](https://github.com/sunerpy/voltip/issues) گزارش بده یا از بخش Feedback پایین نوار کناری اپ پیشنهاد بده.

## مشارکت

Issue و pull request پذیرفته می‌شود. [AGENTS.md](../../AGENTS.md) ساختار و قواعد کد را دارد، [CONTRIBUTING.md](../../CONTRIBUTING.md) روند کار را؛ مشکلات امنیتی را همان‌طور که در [SECURITY.md](../../SECURITY.md) گفته شده گزارش بده.

## مجوز

[GNU Affero General Public License v3.0 or later](../../LICENSE) (AGPL-3.0-or-later). نسخه‌های 0.0.20 و قدیمی‌تر تحت Apache License 2.0 منتشر شده‌اند و همان مجوز را حفظ می‌کنند.
