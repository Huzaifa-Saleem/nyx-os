//! Two services find each other by name and delegate a scoped capability over
//! an IPC port — the way authority moves between processes in Nyx.
//!
//!   cargo run -p nyx-ipc --example relay

use nyx_core::{Access, Capability, Scope, Subject};
use nyx_ipc::{Ipc, Message};

fn main() {
    let mut ipc = Ipc::new();
    let filesd = Subject::system("filesd");
    let editor = Subject::app("com.acme.editor");

    // The editor publishes an inbox; services discover it by name.
    let inbox = ipc.create_port(&editor, "com.acme.editor.inbox").unwrap();
    println!(
        "editor published port '{}' (#{})\n",
        ipc.endpoint(inbox).unwrap().name,
        inbox.0
    );

    // filesd delegates read/write on a specific path to the editor.
    let granted = Capability::named(Scope::Files, Access::ReadWrite, "~/Projects");
    println!("filesd → delegating  {granted}  to the editor over IPC");
    ipc.send_to(
        "com.acme.editor.inbox",
        Message::text(filesd, "Here is access to ~/Projects").with_capability(granted),
    )
    .unwrap();

    // The editor receives the message; delegation takes effect on recv.
    let msg = ipc.recv(inbox).unwrap();
    println!("editor received from '{}': \"{}\"", msg.from, msg.text_body());
    println!("  (+ {} delegated capability)\n", msg.capabilities.len());

    // The editor can now act within the granted path — but only there.
    for path in ["~/Projects", "~/Secrets"] {
        let want = Capability::named(Scope::Files, Access::Read, path);
        let ok = ipc.has_capability("com.acme.editor", &want);
        println!("editor may {want}?  {}", if ok { "yes" } else { "no" });
    }
}
