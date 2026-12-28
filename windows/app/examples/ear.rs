//! 测读屏用的听筒：和“讲述人”用同一套接口，从外面听 Mio 的窗口，也能替人点。一行一条命令，见 scripts/lab/drive.py 的 Ear。
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() -> windows::core::Result<()> { ear::run() }

#[cfg(windows)]
mod ear {
    use std::io::{BufRead, Write};

    use windows::Win32::Foundation::POINT;
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Accessibility::*;
    use windows::core::*;

    fn say(line: impl AsRef<str>) {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{}", line.as_ref()).and_then(|()| out.flush());
    }

    fn text(b: &BSTR) -> String { String::from_utf16_lossy(b) }

    #[implement(IUIAutomationNotificationEventHandler, IUIAutomationFocusChangedEventHandler)]
    struct Heard;
    impl IUIAutomationNotificationEventHandler_Impl for Heard_Impl {
        fn HandleNotificationEvent(&self, _: Ref<IUIAutomationElement>, _: NotificationKind, _: NotificationProcessing, words: &BSTR, id: &BSTR) -> Result<()> {
            if *id == "mio" { say(format!("!说 {}", text(words).replace('\n', " / "))); }
            Ok(())
        }
    }
    impl IUIAutomationFocusChangedEventHandler_Impl for Heard_Impl {
        fn HandleFocusChangedEvent(&self, e: Ref<IUIAutomationElement>) -> Result<()> {
            if let Some(e) = e.as_ref() { say(format!("!到 {}", line(e))); }
            Ok(())
        }
    }

    fn line(e: &IUIAutomationElement) -> String {
        unsafe {
            let kind = e.CurrentControlType().unwrap_or_default();
            let kind = match kind {
                UIA_ButtonControlTypeId => "按钮".into(),
                UIA_TextControlTypeId => "文字".into(),
                UIA_EditControlTypeId => "输入框".into(),
                UIA_TabItemControlTypeId => "标签".into(),
                UIA_RadioButtonControlTypeId => "单选".into(),
                UIA_MenuItemControlTypeId => "菜单项".into(),
                UIA_ImageControlTypeId => "图".into(),
                UIA_WindowControlTypeId => "窗口".into(),
                UIA_PaneControlTypeId => "窗格".into(),
                k => k.0.to_string(),
            };
            let mut out = format!("{kind} [{}]", text(&e.CurrentName().unwrap_or_default()));
            if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) { out += &format!(" ={}", text(&p.CurrentValue().unwrap_or_default())); }
            if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) { out += if p.CurrentToggleState() == Ok(ToggleState_On) { " 开" } else { " 关" }; }
            if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) { out += if p.CurrentIsSelected().is_ok_and(|b| b.as_bool()) { " 选中" } else { " 没选" }; }
            if e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).is_ok() { out += " 能点"; }
            if e.cast::<IUIAutomationElement8>().and_then(|e| e.CurrentHeadingLevel()).is_ok_and(|h| h != HeadingLevel_None) { out += " 标题"; }
            if !e.CurrentIsEnabled().is_ok_and(|b| b.as_bool()) { out += " 灰的"; }
            if e.CurrentHasKeyboardFocus().is_ok_and(|b| b.as_bool()) { out += " 焦点"; }
            if e.CurrentIsOffscreen().is_ok_and(|b| b.as_bool()) { out += " 看不见"; }
            let r = e.CurrentBoundingRectangle().unwrap_or_default();
            out + &format!(" @{},{} {}×{}", r.left, r.top, r.right - r.left, r.bottom - r.top)
        }
    }

    fn walk(all: &IUIAutomationTreeWalker, e: &IUIAutomationElement, deep: usize) {
        say(format!("{}{}", "  ".repeat(deep), line(e)));
        let mut kid = unsafe { all.GetFirstChildElement(e) };
        while let Ok(k) = kid {
            walk(all, &k, deep + 1);
            kid = unsafe { all.GetNextSiblingElement(&k) };
        }
    }

    pub fn run() -> Result<()> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let ui: IUIAutomation5 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            let (root, all) = (ui.GetRootElement()?, ui.RawViewWalker()?);
            let (hears, moves): (IUIAutomationNotificationEventHandler, IUIAutomationFocusChangedEventHandler) = (Heard.into(), Heard.into());
            ui.AddNotificationEventHandler(&root, TreeScope_Subtree, None, &hears)?;
            ui.AddFocusChangedEventHandler(None, &moves)?;
            // 只看 Mio 自己的窗口，别的程序的不碰
            let tops = || -> Result<Vec<IUIAutomationElement>> {
                let found = root.FindAll(TreeScope_Children, &ui.CreatePropertyCondition(UIA_NamePropertyId, &"Mio".into())?)?;
                (0..found.Length()?).map(|i| found.GetElement(i)).collect()
            };
            let pick = |name: &str| -> Result<IUIAutomationElement> {
                let named = ui.CreatePropertyCondition(UIA_NamePropertyId, &name.into())?;
                tops()?.iter().find_map(|t| t.FindFirst(TreeScope_Descendants, &named).ok()).ok_or_else(Error::empty)
            };
            say("ready");
            for l in std::io::stdin().lock().lines().map_while(std::result::Result::ok) {
                let (what, rest) = l.split_once(' ').unwrap_or((&l, ""));
                let done: Result<()> = (|| {
                    match what {
                        "hear" => tops()?.iter().for_each(|t| walk(&all, t, 0)),
                        "now" => say(line(&ui.GetFocusedElement()?)),
                        "focus" => pick(rest)?.SetFocus()?,
                        "write" => {
                            let (name, words) = rest.split_once('=').unwrap_or((rest, ""));
                            let field = ui.CreateAndCondition(&ui.CreatePropertyCondition(UIA_NamePropertyId, &name.into())?, &ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_EditControlTypeId.0.into())?)?;
                            tops()?.iter().find_map(|t| t.FindFirst(TreeScope_Descendants, &field).ok()).ok_or_else(Error::empty)?.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)?.SetValue(&words.into())?;
                        }
                        "press" => {
                            let e = pick(rest)?;
                            if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) { p.Invoke()?; }
                            else if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) { p.Toggle()?; }
                            else { e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)?.Select()?; }
                        }
                        "under" => {
                            let mut at = rest.split(' ').filter_map(|v| v.parse().ok());
                            say(line(&ui.ElementFromPoint(POINT { x: at.next().unwrap_or(0), y: at.next().unwrap_or(0) })?));
                        }
                        _ => say("没有这条命令"),
                    }
                    Ok(())
                })();
                if let Err(e) = done { say(format!("没成：{e}")); }
                say(".");
            }
            Ok(())
        }
    }
}
