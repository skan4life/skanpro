# SKANPro — specification (owner's words + acceptance criteria)

## Project statement (project description, verbatim)

> Làm một trang web như Edge, google chrom, cốc cốc!
> Viết bằng rust, tối ưu thích hợp với tất cả thiết bị, macos, window!
> Web nhanh Tiện Lợi, Bỏ hết mấy cái rờm ra của mấy trang web hiện có, simple, đẹp! Không có AI

## Why (owner, 2026-12-07, verbatim)

> tôi muốn tạo 1 ứng dụng như edge và chrom á, vì 2 ứng dụng đó khá nặng và lagg ăn ram cpu. hiện giờ đang có trend tạo ứng dụng lại bằng rust á! như discord mở chỉ mấy mấy mili giây rất nhanh và ăn ít ram cpu nhẹ rất nhẹ

## Requirements (owner, 2026-12-07, verbatim)

> 1. Ung dụng tên là SKANPro. Ung dụng viết bằng rust nhanh tối ưu cực đại, tối ưu không ăn ram, cpu. Có thể tải trên MACos và Window 11.
> 2. Giao diện nảy, một chút kính glass, Làm sao mà không được giống AI nhé, nhưng phải đơn giản và dễ nhìn, không lộn xộn, có trọng tâm rõ ràng, tìm kiếm mặc định là Google.
> 3. Thay vì tab nằm trên đầu như các web khác. những trang tab sẽ hiện thị kiểu thanh home như macos á hot bar á. nảy nảy. nằm ở dưới nha, và có kích thức nhất định phù hợp, có thể chỉnh sửa trong setting các thứ! khi mở nhiều tab nó tự thu nhỏ các thanh tab lại cho vừa với hotbar, có setting thu gọn các thứ.
> 4. Viết bằng ngôn ngữ lập trình tiếng anh nha, để dịch ra nhiều ngôn ngữ khác cho tiện, mặc định tải ap là tiếng việt nhé!
> 5. Bạn hãy tự nghiêm cứu tạo một phần mở rộng extencition chặn quản cáo, nghiêm cứu tải về các thứ các ex chặn quản cáo khác tìm lỗi bug, chậm các thứu rồi viết lại để mặc định ở web của tôi! tiêu chí phần chặn quản cáo là phải hiện đại mới nhất không ai bắt kiệm, nhanh gọn lẹ, hiện thị đã chặn bao nhiêu quản cáo, rõ ràng các phần setting rõ ràng. tự thu thập lỗi để từ từ báo cáo các thứ để update hoàn thiện. chặn được quản cáo youtube như adgurd, mà adgurd chặn lâu lâu bị lỗi mạng có vài video nó không chặn nữa, và chặn khá lâu!
> 6. quan trọng là phải hiểu sâu youtube làm cho người khi vào web youtube chặn quản cáo mượt, videwo không lỗi cách thứ, thu nhỏ video có thể qua tab khác mà vẫn xem video được!
>
> Bạn phải nghiêm cứu kĩ càng tất cả nhé! Tự làm hoàn thiện test bug các thứ, xong gửi tôi 2 bản 1 cho macos và window nhé. cẬP NHẬT file dự án để mỗi lần sửa bạn có thể hiểu được ngữ cảnh chi tiết nhất!

Engine choice: the owner was offered (A) system WebView, (B) embedded Chromium/CEF, (C) Servo and continued the
conversation on the basis of (A) ("theo cách a còn gì nữa không"). (A) is the working decision. See DECISIONS D-001.

## Interpretation and acceptance criteria

| # | Requirement | Done when |
|---|---|---|
| R1 | Named SKANPro, Rust, Windows 11 + macOS | Both builds launch, browse, and identify as SKANPro. |
| R2 | Maximum lightness | Cold start to usable chrome is visibly faster than Edge/Chrome on the same PC; idle CPU ≈ 0 %; shell process ≤ ~40 MB; background tabs stop using CPU. Numbers recorded in `docs/PROGRESS.md` (measured, not claimed). |
| R3 | Bouncy, slightly glassy, simple UI with one focal point; must not look AI-made | Spring animations on tab open/close/hover/press; glass material on chrome; restrained palette, no purple gradients, no emoji icons, no decorative clutter. Owner approves the look. |
| R4 | Google is the default search | Typing non-URL text in the address bar or new-tab search searches Google. |
| R5 | Tabs in a bottom dock | Dock at the bottom with bouncy items; size setting (S/M/L); compact mode; items shrink automatically when many tabs are open, then scroll. |
| R6 | English source, Vietnamese default, translatable | No hard-coded UI strings; `en.json` complete; `vi.json` complete and selected by default; language switch in settings. |
| R7 | Built-in ad blocker ("Shield") | Blocks ads/trackers by default; toolbar counter of blocked requests per page + lifetime total; clear settings (on/off, per-site allow, lists, update now); automatic list updates; local diagnostics log of failures; measurable page-load benefit. |
| R8 | YouTube | No pre-roll/mid-roll ads on normal videos in routine use, without the multi-second black-screen delay; no playback breakage; when an ad does slip through it is auto-skipped, logged, and triggers a rules refresh. |
| R9 | Mini player | A video can be popped into a small always-on-top player and keeps playing while the user uses other tabs. |
| R10 | Two deliverables | Windows build (x64) and macOS build (Apple Silicon + Intel) delivered with install notes. |
| R11 | Project files kept current | `CLAUDE.md` + `docs/` updated every session so a fresh session has full context. |

## Goals, non-goals, anti-goals

**Goals:** fast launch, low RAM/CPU, calm UI, the dock, strong ad blocking incl. YouTube, mini player, Vietnamese-first.

**Non-goals (for now):** our own rendering engine; Chrome Web Store extensions; cross-device sync; accounts; mobile; password manager beyond what the system WebView offers.

**Anti-goals (would make it a failure even if it works):** any AI feature; news feeds, shopping, sidebars, promos; background processes after exit;
a UI that looks like a template; telemetry that leaves the machine without explicit opt-in.

## Honest limits (told to the owner)

- The active tab's memory is dominated by the web page and the system engine (same engine as Edge on Windows). SKANPro wins on everything around it: launch, shell, background tabs, ads, no services.
- No ad blocker can guarantee 100 % on YouTube forever; SKANPro tracks uBlock Origin's rules (updated hours after YouTube changes) and adds fallbacks.
- Unsigned builds trigger SmartScreen (Windows) and Gatekeeper (macOS) warnings until code-signing certificates are bought.
