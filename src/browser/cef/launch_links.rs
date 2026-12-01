pub(super) enum LaunchLinks {
    Starting(Vec<String>),
    Ready,
}

impl LaunchLinks {
    pub(super) fn receive(&mut self, url: String) -> Option<String> {
        match self {
            Self::Starting(pending) => {
                pending.push(url);
                None
            }
            Self::Ready => Some(url),
        }
    }

    pub(super) fn window_ready(&mut self) -> Vec<String> {
        match std::mem::replace(self, Self::Ready) {
            Self::Starting(pending) => pending,
            Self::Ready => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cold_links_wait_for_the_window_and_drain_in_order_once() {
        let mut links = LaunchLinks::Starting(Vec::new());
        let first = "http://127.0.0.1:8081/cold?q=a%20b#first";
        let second = "https://127.0.0.1:8443/cold?next=%2F#second";

        assert_eq!(links.receive(first.into()), None);
        assert_eq!(links.receive(second.into()), None);
        assert_eq!(links.window_ready(), [first, second]);
        assert!(links.window_ready().is_empty());
    }

    #[test]
    fn warm_links_are_available_immediately() {
        let mut links = LaunchLinks::Starting(Vec::new());
        assert!(links.window_ready().is_empty());
        for url in ["http://127.0.0.1:8081/warm", "https://127.0.0.1:8443/warm"] {
            assert_eq!(links.receive(url.into()).as_deref(), Some(url));
        }
        assert!(links.window_ready().is_empty());
    }
}
