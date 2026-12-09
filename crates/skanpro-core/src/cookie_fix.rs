//! Pages that a server turns away because the cookies sent with them have
//! grown too big (D-145). A site may keep up to 180 cookies of up to 4 KB
//! each in the engine (Chromium's CookieMonster), and the engine sends
//! every one of them with every request, while servers refuse a request
//! whose Cookie line is longer than about 8 KB (nginx's default buffer;
//! Apache's 8190 bytes): "400 Bad Request: Request Header Or Cookie Too
//! Large", or 431. The page then stays broken until that site's cookies are
//! cleared, which other browsers leave to the person.
//!
//! SKANPro trims them itself, as little as it can: first the cookies that
//! the site's scripts set (measurement and test cookies, mostly; they are
//! what grows), biggest first, until the line is short again; the cookies
//! only the server sees (`HttpOnly`, where sign-ins usually live) stay.
//! Only if the server still refuses the page do all of that page's cookies
//! go.

/// The Cookie line SKANPro trims down to: half of the smallest limit that
/// common servers set, so that the request's other lines fit beside it.
pub const TARGET: usize = 4096;

/// A Cookie line this long is past what nginx and Apache take (8 KB with
/// the line's name), so a 400 is put down to it even when the server's
/// page does not say why (Google's says only "Your client has issued a
/// malformed or illegal request"). Shorter, a 400 is put down to the
/// cookies only when the server's page speaks of them or of the request's
/// headers: a page refused for another reason must not cost a sign-in.
pub const PAST_LIMITS: usize = 8000;

/// What is known of a cookie the engine sends with the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    /// Its name and value, as long as they are in the Cookie line.
    pub size: usize,
    /// Only the server sees it; the page's scripts cannot.
    pub http_only: bool,
}

impl Crumb {
    pub fn new(name: &str, value: &str, http_only: bool) -> Self {
        Self { size: name.len() + 1 + value.len(), http_only }
    }
}

/// How hard to try: `Light` first, `All` if the server refuses the page
/// again soon after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Light,
    All,
}

/// How long the Cookie line of these cookies is (`a=1; b=2`).
pub fn line_size(crumbs: &[Crumb]) -> usize {
    crumbs.iter().map(|c| c.size).sum::<usize>() + 2 * crumbs.len().saturating_sub(1)
}

/// Whether the server's page (its title and first words) says the request's
/// cookies or headers were too much: "Request Header Or Cookie Too Large"
/// (nginx), "Size of a request header field exceeds server limit"
/// (Apache), "The size of the request headers is too long" (IIS).
pub fn speaks_of_headers(text: &str) -> bool {
    let text = text.to_lowercase();
    text.contains("cookie") || text.contains("header")
}

/// Which cookies to drop (indexes into `crumbs`), or None when the cookies
/// are not why the page was refused: the line is short, or not past
/// servers' limits while nothing `said` that they were the cause.
pub fn plan(crumbs: &[Crumb], step: Step, said: bool) -> Option<Vec<usize>> {
    let mut left = line_size(crumbs);
    if left <= TARGET || (!said && left < PAST_LIMITS) {
        return None;
    }
    if step == Step::All {
        return Some((0..crumbs.len()).collect());
    }
    let mut seen: Vec<usize> = (0..crumbs.len()).filter(|&i| !crumbs[i].http_only).collect();
    seen.sort_by_key(|&i| std::cmp::Reverse(crumbs[i].size));
    let mut drop = Vec::new();
    for i in seen {
        if left <= TARGET {
            break;
        }
        left -= crumbs[i].size + 2;
        drop.push(i);
    }
    // Nothing the scripts set is in the way: only the server's own
    // cookies are left to drop.
    if drop.is_empty() {
        return Some((0..crumbs.len()).collect());
    }
    Some(drop)
}

/// What came of trimming a page's cookies, for the app and its trace.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trimmed {
    /// The Cookie line before and after, in bytes.
    pub before: usize,
    pub after: usize,
    /// Cookies dropped, and of those, ones only the server saw.
    pub dropped: usize,
    pub server_only: usize,
}

/// `plan`, carried out on a list: what stays, and the account of it.
pub fn trim(crumbs: &[Crumb], step: Step, said: bool) -> (Vec<usize>, Trimmed) {
    let before = line_size(crumbs);
    let Some(drop) = plan(crumbs, step, said) else {
        return (Vec::new(), Trimmed { before, after: before, ..Default::default() });
    };
    let kept: Vec<Crumb> = (0..crumbs.len()).filter(|i| !drop.contains(i)).map(|i| crumbs[i].clone()).collect();
    let server_only = drop.iter().filter(|&&i| crumbs[i].http_only).count();
    let account = Trimmed { before, after: line_size(&kept), dropped: drop.len(), server_only };
    (drop, account)
}

/// A server's answer that may mean the request's lines were too long:
/// 400 (nginx, Apache, Google say it so) and 431 (RFC 6585).
pub fn may_be_too_big(status: u16) -> bool {
    status == 400 || status == 431
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> Vec<Crumb> {
        let mut crumbs = vec![Crumb::new("session", &"s".repeat(200), true), Crumb::new("lang", "vi", false)];
        // Test and measurement cookies a site's scripts pile up.
        for i in 0..14 {
            crumbs.push(Crumb::new(&format!("_ab_{i}"), &"x".repeat(300 + i * 40), false));
        }
        crumbs
    }

    #[test]
    fn measures_the_line_as_it_is_sent() {
        assert_eq!(line_size(&[Crumb::new("a", "1", false), Crumb::new("bb", "22", true)]), "a=1; bb=22".len());
        assert_eq!(line_size(&[]), 0);
    }

    #[test]
    fn a_short_line_is_not_why_a_page_was_refused() {
        assert_eq!(plan(&[Crumb::new("a", &"1".repeat(3000), false)], Step::Light, true), None);
        assert_eq!(plan(&[Crumb::new("a", &"1".repeat(3000), false)], Step::All, true), None);
    }

    #[test]
    fn drops_the_biggest_cookies_of_scripts_first_and_keeps_the_sign_in() {
        let crumbs = site();
        assert!(line_size(&crumbs) > 8000);
        let (drop, account) = trim(&crumbs, Step::Light, true);
        assert!(!drop.contains(&0), "the server's own cookie stays");
        assert!(!drop.contains(&1), "a small one stays: the line was short enough before it");
        assert!(account.after <= TARGET && account.after < account.before);
        assert_eq!(account.server_only, 0);
        // Biggest first: whatever is dropped is bigger than whatever of
        // the scripts' stays.
        let smallest_dropped = drop.iter().map(|&i| crumbs[i].size).min().unwrap();
        let biggest_kept = (2..crumbs.len()).filter(|i| !drop.contains(i)).map(|i| crumbs[i].size).max().unwrap_or(0);
        assert!(smallest_dropped >= biggest_kept);
    }

    #[test]
    fn when_only_the_servers_own_cookies_are_big_they_go() {
        let crumbs: Vec<Crumb> = (0..4).map(|i| Crumb::new(&format!("auth{i}"), &"a".repeat(2500), true)).collect();
        let (drop, account) = trim(&crumbs, Step::Light, true);
        assert_eq!(drop.len(), 4);
        assert_eq!(account.server_only, 4);
        assert_eq!(account.after, 0);
    }

    #[test]
    fn the_second_step_drops_everything() {
        let crumbs = site();
        let (drop, account) = trim(&crumbs, Step::All, true);
        assert_eq!(drop.len(), crumbs.len());
        assert_eq!(account.after, 0);
        assert_eq!(account.server_only, 1);
    }

    #[test]
    fn a_400_that_says_nothing_is_put_down_to_cookies_only_past_servers_limits() {
        // 6 KB: too much for some servers, not for most; the page did not
        // say why, so nothing is dropped (a sign-in might be).
        let some: Vec<Crumb> = (0..6).map(|i| Crumb::new(&format!("c{i}"), &"v".repeat(1000), false)).collect();
        assert!(line_size(&some) > TARGET && line_size(&some) < PAST_LIMITS);
        assert_eq!(plan(&some, Step::Light, false), None);
        assert!(plan(&some, Step::Light, true).is_some());
        // 10 KB: past nginx's and Apache's limits.
        let many: Vec<Crumb> = (0..10).map(|i| Crumb::new(&format!("c{i}"), &"v".repeat(1000), false)).collect();
        assert!(plan(&many, Step::Light, false).is_some());
    }

    #[test]
    fn servers_pages_that_speak_of_headers() {
        assert!(speaks_of_headers("400 Request Header Or Cookie Too Large"));
        assert!(speaks_of_headers("Bad Request. Size of a request header field exceeds server limit."));
        assert!(speaks_of_headers("HTTP Error 400. The size of the request headers is too long."));
        assert!(!speaks_of_headers("400. That's an error. Your client has issued a malformed or illegal request."));
    }

    #[test]
    fn only_some_answers_may_mean_too_big() {
        assert!(may_be_too_big(400) && may_be_too_big(431));
        assert!(!may_be_too_big(404) && !may_be_too_big(413) && !may_be_too_big(200));
    }
}
