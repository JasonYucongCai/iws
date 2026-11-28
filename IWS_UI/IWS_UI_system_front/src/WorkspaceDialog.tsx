import { useEffect, useId, useRef, type ReactNode } from "react";
import { X } from "lucide-react";

export function WorkspaceDialog({ title, close, children, busy = false }: { title: string; close: () => void; children: ReactNode; busy?: boolean }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const heading = useId();
  useEffect(() => {
    const element = dialog.current;
    element?.showModal();
    return () => element?.close();
  }, []);
  return <dialog ref={dialog} className="workspace-dialog" aria-labelledby={heading}
    onCancel={(event) => { event.preventDefault(); if (!busy) close(); }}
    onKeyDown={(event) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      if (!busy) close();
    }}>
    <div className="panel-heading"><h2 id={heading}>{title}</h2><button className="icon-button" title="Close" aria-label="Close" disabled={busy} onClick={close}><X size={18} /></button></div>
    {children}
  </dialog>;
}