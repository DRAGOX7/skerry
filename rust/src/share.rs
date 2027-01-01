//! Windows' own Share, for files of the shelf.

use std::cell::RefCell;
use windows::core::{factory, AgileReference, Interface, Result, HSTRING};
use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
use windows::Foundation::TypedEventHandler;
use windows::Storage::{IStorageItem, StorageFile, StorageFolder};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::IDataTransferManagerInterop;
use windows_collections::IIterable;

/// It may go from one thread to another.
pub type File = AgileReference<IStorageItem>;

/// The files as Windows wants them. Waits for the disk, so not on the island's own thread.
pub fn items(paths: &[String]) -> Option<Vec<File>> {
    let one = |p: &String| -> Result<File> {
        let h = HSTRING::from(p);
        AgileReference::new(&if std::path::Path::new(p).is_dir() { StorageFolder::GetFolderFromPathAsync(&h)?.join()?.cast::<IStorageItem>()? } else { StorageFile::GetFileFromPathAsync(&h)?.join()?.cast()? })
    };
    paths.iter().map(|p| one(p).ok()).collect()
}

thread_local! { static ASKED: RefCell<Option<(DataTransferManager, i64)>> = const { RefCell::new(None) }; }

/// Opens Windows' list of apps and devices to send them to.
pub fn show(window: HWND, title: &str, items: Vec<File>) -> Result<()> {
    unsafe {
        let by = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
        let m: DataTransferManager = by.GetForWindow(window)?;
        ASKED.with(|a| if let Some((m, t)) = a.borrow_mut().take() { let _ = m.RemoveDataRequested(t); });
        let title = HSTRING::from(title);
        let t = m.DataRequested(&TypedEventHandler::<DataTransferManager, DataRequestedEventArgs>::new(move |_, a| {
            let Some(a) = a.as_ref() else { return Ok(()) };
            let d = a.Request()?.Data()?;
            d.Properties()?.SetTitle(&title)?;
            let all = items.iter().map(|i| i.resolve().map(Some)).collect::<Result<Vec<_>>>()?;
            d.SetStorageItemsReadOnly(&IIterable::<IStorageItem>::from(all))
        }))?;
        ASKED.with(|a| *a.borrow_mut() = Some((m, t)));
        by.ShowShareUIForWindow(window)
    }
}
