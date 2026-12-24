use block2::RcBlock;
use objc2::rc::{autoreleasepool, Retained};
use objc2_foundation::*;
use std::sync::mpsc::channel;

const MAX_BODY: usize = 8 * 1024 * 1024;

pub struct Client(Retained<NSURLSession>);

impl Client {
    pub fn new() -> Result<Client, String> {
        // Without a cache on disk: scores must be fresh, and logos are stored by ourselves.
        let settings = NSURLSessionConfiguration::ephemeralSessionConfiguration();
        settings.setTimeoutIntervalForRequest(10.0);
        settings.setTimeoutIntervalForResource(30.0);
        settings.setURLCache(None);
        Ok(Client(NSURLSession::sessionWithConfiguration(&settings)))
    }

    /// Waits for the answer, so it is only for the worker's thread.
    pub fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        autoreleasepool(|_| {
            let url = NSURL::URLWithString(&NSString::from_str(url)).filter(|_| url.starts_with("https://"))
                .ok_or("địa chỉ không an toàn")?;
            let (sender, receiver) = channel();
            let done = RcBlock::new(move |data: *mut NSData, response: *mut NSURLResponse, error: *mut NSError| {
                // SAFETY: each is null or valid during the call.
                let (data, response, error) = unsafe { (data.as_ref(), response.as_ref(), error.as_ref()) };
                let status = response.and_then(|r| r.downcast_ref::<NSHTTPURLResponse>()).map_or(0, |r| r.statusCode());
                let _ = sender.send(match (data, error) {
                    (_, Some(error)) => Err(error.localizedDescription().to_string()),
                    _ if status != 200 => Err(format!("HTTP {status}")),
                    (Some(data), _) if data.length() <= MAX_BODY => Ok(data.to_vec()),
                    _ => Err("phản hồi quá lớn".into()),
                });
            });
            // SAFETY: the block takes what this method hands out, and everything in it may move to another thread.
            let task = unsafe { self.0.dataTaskWithURL_completionHandler(&url, &done) };
            task.resume();
            receiver.recv().map_err(|_| "yêu cầu bị hủy".to_string())?
        })
    }
}
