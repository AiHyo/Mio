//! 读屏：告诉“讲述人”这类软件画面上有什么。它们从别的线程来问，给的是一份抄下来的清单；要点什么，转告主线程去点。
#![allow(non_upper_case_globals)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{CHILDID_SELF, OBJID_CLIENT};
use windows::core::*;

use super::event::{Far, send};
use crate::ui::host::Host;
use crate::ui::node::{Kind, Node, Role};

#[derive(Clone, PartialEq)]
struct Item {
    id: u64,
    role: Role,
    name: String,
    help: String,
    /// 输入框里现在的字
    value: Option<String>,
    acts: bool,
    on: bool,
    /// 在窗口里的哪里，像素
    at: [f64; 4],
}

#[derive(Default)]
struct List {
    hwnd: isize,
    name: String,
    items: Vec<Item>,
    focus: Option<u64>,
    /// 开着的确认框
    asking: Option<u64>,
}
type Shared = Arc<Mutex<List>>;

thread_local! {
    /// 有人在听的窗口才记，没人听就什么都不做
    static ASKED: RefCell<HashMap<isize, Shared>> = RefCell::new(HashMap::new());
}

/// 有人来问这个窗口里有什么
pub fn answer(h: HWND, w: WPARAM, l: LPARAM) -> LRESULT {
    let list = list(h);
    super::hear(h);
    let root: IRawElementProviderSimple = Voice { list, id: 0 }.into();
    unsafe { UiaReturnRawElementProvider(h, w, l, &root) }
}
fn list(h: HWND) -> Shared { ASKED.with_borrow_mut(|all| all.entry(h.0 as isize).or_insert_with(|| Arc::new(Mutex::new(List { hwnd: h.0 as isize, ..Default::default() }))).clone()) }
/// 窗口没了。还攥在别人手里的那几份，从此什么都答不上来
pub fn forget(h: HWND) {
    let Some(list) = ASKED.with_borrow_mut(|all| all.remove(&(h.0 as isize))) else { return };
    *list.lock().unwrap() = List::default();
    unsafe { UiaReturnRawElementProvider(h, WPARAM(0), LPARAM(0), None) };
}

/// 能点的，和不在能点的东西里面的字
pub fn gather<'a>(n: &'a Node, inside: bool, out: &mut Vec<&'a Node>) {
    if n.covered || matches!(&n.kind, Kind::Text(t) if t.words.is_empty()) { return; }
    let acts = n.act.is_some() || matches!(n.kind, Kind::Field(_));
    let mut busy = false;
    n.walk(&mut |k| busy |= k.act.is_some() || matches!(k.kind, Kind::Field(_)));
    // 起了名字的一整块当一样念，里面还有能点的就分开念
    let says = !inside && (matches!(n.kind, Kind::Text(_) | Kind::Rich(_)) || n.label.is_some() && !busy);
    if acts || says { out.push(n); }
    for k in &n.kids { gather(k, inside || acts || says, out); }
}

/// 画面变了，清单重新抄一份；变了什么，告诉正在听的
pub fn refresh(host: &Host, name: &str, news: Option<&str>) {
    // 刚冒出来的窗口还没人问过，有人在听就先记上，不然第一句话念不到
    if !unsafe { UiaClientsAreListening() }.as_bool() && ASKED.with_borrow(|all| !all.contains_key(&(host.hwnd.0 as isize))) { return; }
    let shared = list(host.hwnd);
    let (top, mut nodes) = (host.tree.trapped(), vec![]);
    gather(top.unwrap_or(&host.tree), false, &mut nodes);
    let asking = top.filter(|n| n.role == Role::Dialog).map(|n| n.id);
    let items: Vec<_> = nodes
        .into_iter()
        .filter_map(|n| {
            let (at, clip) = host.place(n.id)?;
            let (top, bottom) = (at.y.max(clip.y), (at.y + at.h).min(clip.y + clip.h).max(at.y.max(clip.y)));
            // 正在打字的那一格是真的输入框，系统自己会说
            (host.editing() != Some(n.id)).then(|| Item { id: n.id, role: n.role, name: n.spoken(), help: n.tip.as_deref().filter(|t| *t != n.spoken()).unwrap_or_default().into(), value: if let Kind::Field(f) = &n.kind { Some(if f.secret { String::new() } else { f.value.clone() }) } else { None }, acts: n.act.is_some() || matches!(n.kind, Kind::Field(_)), on: n.enabled, at: { let r = host.pixels(crate::ui::node::Rect::new(at.x, top, at.w, bottom - top)); [r.x, r.y, r.w, r.h].map(f64::from) } })
        })
        .collect();
    // 正在打字的那一格不在清单里
    let focus = host.focused().filter(|id| host.editing() != Some(*id));
    // 确认框连下面的说明一起念；日历这种没有标题的念名字
    let title = top.map(Node::spoken).unwrap_or_default();
    let question = if items.iter().any(|i| i.name == title) { items.iter().filter(|i| !i.acts).map(|i| i.name.clone()).collect::<Vec<_>>().join("\n") } else { title };
    let (moved, turned, asked) = {
        let mut l = shared.lock().unwrap();
        let ids = |v: &[Item]| v.iter().map(|i| (i.id, i.name.clone(), i.value.clone(), i.on)).collect::<Vec<_>>();
        let out = (ids(&l.items) != ids(&items), l.focus != focus, asking.is_some() && l.asking != asking);
        (l.name, l.items, l.focus, l.asking) = (name.into(), items, focus, asking);
        out
    };
    unsafe {
        if !UiaClientsAreListening().as_bool() { return; }
        let voice = |id| -> IRawElementProviderSimple { Voice { list: shared.clone(), id }.into() };
        if moved { let _ = UiaRaiseStructureChangedEvent(&voice(0), StructureChangeType_ChildrenInvalidated, std::ptr::null_mut(), 0); }
        if let Some(id) = focus.filter(|_| turned) { let _ = UiaRaiseAutomationEvent(&voice(id), UIA_AutomationFocusChangedEventId); }
        for words in news.into_iter().chain(asked.then_some(&*question)) { let _ = UiaRaiseNotificationEvent(&voice(0), NotificationKind_Other, NotificationProcessing_ImportantMostRecent, &words.into(), &"mio".into()); }
    }
}

/// 给真的输入框起个名字，不然只会念“编辑”
pub fn label(edit: HWND, words: &str) {
    unsafe {
        if !UiaClientsAreListening().as_bool() || CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() { return; }
        if let Ok(s) = CoCreateInstance::<_, IAccPropServices>(&CAccPropServices, None, CLSCTX_INPROC_SERVER) { let _ = s.SetHwndPropStr(edit, OBJID_CLIENT.0 as u32, CHILDID_SELF, PROPID_ACC_NAME, &HSTRING::from(words)); }
        CoUninitialize();
    }
}

/// 画面上的一样东西。0 是整个窗口
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot, IInvokeProvider, IToggleProvider, ISelectionItemProvider, IValueProvider)]
struct Voice {
    list: Shared,
    id: u64,
}

impl Voice {
    fn other(&self, id: u64) -> IRawElementProviderFragment { Self { list: self.list.clone(), id }.into() }
    /// 已经不在画面上的，照系统的规矩回答“没有了”
    fn item(&self) -> Result<Item> { self.list.lock().unwrap().items.iter().find(|i| i.id == self.id).cloned().ok_or_else(lost) }
    /// 窗口没了也一样
    fn hwnd(&self) -> Result<isize> { Some(self.list.lock().unwrap().hwnd).filter(|h| *h != 0).ok_or_else(lost) }
    /// 窗口里的左上角在屏幕上的哪里
    fn origin(&self) -> Result<(f64, f64)> {
        let mut at = POINT::default();
        let _ = unsafe { ClientToScreen(HWND(self.hwnd()? as _), &mut at) };
        Ok((f64::from(at.x), f64::from(at.y)))
    }
    fn press(&self) -> Result<()> {
        self.item()?;
        send(Far::Press(self.hwnd()?, self.id));
        Ok(())
    }
}

fn lost() -> Error { HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32).into() }
/// 没有就回答“没有”，不算出错
fn none<T>() -> Result<T> { Err(Error::empty()) }

impl IRawElementProviderSimple_Impl for Voice_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> { Ok(ProviderOptions_ServerSideProvider) }
    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        if self.id == 0 { return none(); }
        let i = self.item()?;
        let fits = match pattern {
            UIA_InvokePatternId => i.acts && i.value.is_none() && !matches!(i.role, Role::Toggle(_) | Role::Tab(_) | Role::Choice(_)),
            UIA_ValuePatternId => i.value.is_some(),
            UIA_TogglePatternId => matches!(i.role, Role::Toggle(_)),
            UIA_SelectionItemPatternId => matches!(i.role, Role::Tab(_) | Role::Choice(_)),
            _ => false,
        };
        if fits { self.other(self.id).cast() } else { none() }
    }
    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        if self.id == 0 {
            self.hwnd()?;
            return Ok(match property {
                UIA_NamePropertyId => self.list.lock().unwrap().name.as_str().into(),
                UIA_ControlTypePropertyId => UIA_WindowControlTypeId.0.into(),
                _ => VARIANT::default(),
            });
        }
        let i = self.item()?;
        let kind = match i.role {
            Role::Button | Role::Toggle(_) => UIA_ButtonControlTypeId,
            Role::Tab(_) => UIA_TabItemControlTypeId,
            Role::Choice(_) => UIA_RadioButtonControlTypeId,
            Role::MenuItem => UIA_MenuItemControlTypeId,
            Role::Edit => UIA_EditControlTypeId,
            Role::Image => UIA_ImageControlTypeId,
            Role::Link => UIA_HyperlinkControlTypeId,
            _ if i.acts => UIA_ButtonControlTypeId,
            _ => UIA_TextControlTypeId,
        };
        Ok(match property {
            UIA_NamePropertyId => i.name.as_str().into(),
            UIA_ControlTypePropertyId => kind.0.into(),
            UIA_HelpTextPropertyId => i.help.as_str().into(),
            UIA_IsEnabledPropertyId => i.on.into(),
            UIA_IsKeyboardFocusablePropertyId => (i.acts && i.on).into(),
            UIA_HasKeyboardFocusPropertyId => (self.list.lock().unwrap().focus == Some(self.id)).into(),
            UIA_IsOffscreenPropertyId => (i.at[3] <= 0.0).into(),
            UIA_HeadingLevelPropertyId if i.role == Role::Heading => HeadingLevel2.0.into(),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> { if self.id == 0 { unsafe { UiaHostProviderFromHwnd(HWND(self.hwnd()? as _)) } } else { none() } }
}

impl IRawElementProviderFragment_Impl for Voice_Impl {
    fn Navigate(&self, to: NavigateDirection) -> Result<IRawElementProviderFragment> {
        self.hwnd()?;
        let next = {
            let l = self.list.lock().unwrap();
            let id = |i: Option<usize>| i.and_then(|i| l.items.get(i)).map(|i| i.id);
            let here = l.items.iter().position(|i| i.id == self.id);
            match to {
                NavigateDirection_FirstChild if self.id == 0 => id(Some(0)),
                NavigateDirection_LastChild if self.id == 0 => id(l.items.len().checked_sub(1)),
                NavigateDirection_Parent if self.id != 0 => Some(0),
                NavigateDirection_NextSibling => id(here.map(|i| i + 1)),
                NavigateDirection_PreviousSibling => id(here.and_then(|i| i.checked_sub(1))),
                _ => None,
            }
        };
        next.map_or_else(none, |id| Ok(self.other(id)))
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        if self.id == 0 { return Ok(std::ptr::null_mut()); }
        unsafe {
            let all = SafeArrayCreateVector(VT_I4, 0, 3);
            for (i, v) in [UiaAppendRuntimeId as i32, self.id as i32, (self.id >> 32) as i32].iter().enumerate() { SafeArrayPutElement(all, &(i as i32), (&raw const *v).cast())?; }
            Ok(all)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        // 整个窗口有多大，系统自己知道
        if self.id == 0 { return Ok(UiaRect::default()); }
        let ([x, y, width, height], (left, top)) = (self.item()?.at, self.origin()?);
        Ok(UiaRect { left: left + x, top: top + y, width, height })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> { Ok(std::ptr::null_mut()) }
    fn SetFocus(&self) -> Result<()> {
        if self.id != 0 { send(Far::Focus(self.hwnd()?, self.id)); }
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> { self.other(0).cast() }
}

impl IRawElementProviderFragmentRoot_Impl for Voice_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let (left, top) = self.origin()?;
        let (x, y) = (x - left, y - top);
        let found = self.list.lock().unwrap().items.iter().rev().find(|i| x >= i.at[0] && y >= i.at[1] && x < i.at[0] + i.at[2] && y < i.at[1] + i.at[3]).map_or(0, |i| i.id);
        Ok(self.other(found))
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let focus = self.list.lock().unwrap().focus;
        focus.map_or_else(none, |id| Ok(self.other(id)))
    }
}

impl IInvokeProvider_Impl for Voice_Impl {
    fn Invoke(&self) -> Result<()> { self.press() }
}
impl IToggleProvider_Impl for Voice_Impl {
    fn Toggle(&self) -> Result<()> { self.press() }
    fn ToggleState(&self) -> Result<ToggleState> { Ok(if self.item()?.role == Role::Toggle(true) { ToggleState_On } else { ToggleState_Off }) }
}
impl ISelectionItemProvider_Impl for Voice_Impl {
    fn Select(&self) -> Result<()> { self.press() }
    fn AddToSelection(&self) -> Result<()> { self.press() }
    fn RemoveFromSelection(&self) -> Result<()> { self.press() }
    fn IsSelected(&self) -> Result<BOOL> { Ok(matches!(self.item()?.role, Role::Tab(true) | Role::Choice(true)).into()) }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> { none() }
}
impl IValueProvider_Impl for Voice_Impl {
    fn SetValue(&self, words: &PCWSTR) -> Result<()> {
        self.item()?;
        send(Far::Fill(self.hwnd()?, self.id, unsafe { words.to_string()? }));
        Ok(())
    }
    fn Value(&self) -> Result<BSTR> { Ok(self.item()?.value.unwrap_or_default().into()) }
    fn IsReadOnly(&self) -> Result<BOOL> { Ok((!self.item()?.on).into()) }
}
