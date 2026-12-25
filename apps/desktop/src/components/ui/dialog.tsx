// Local shadcn-style composition over Radix Dialog, with WeKa tokens and explicit labels.
import * as Dialog from '@radix-ui/react-dialog';
import { X } from 'lucide-react';
import { useRef, type ReactNode } from 'react';
import { Button } from './button';
export function Modal({ open, title, description, closeLabel, onClose, locked = false, children }: { open: boolean; title: string; description: string; closeLabel: string; onClose: () => void; locked?: boolean; children: ReactNode }) {
  const opener = useRef<HTMLElement | null>(null);
  return <Dialog.Root open={open} onOpenChange={(value) => { if (!value && !locked) onClose(); }}><Dialog.Portal><Dialog.Overlay className="modal-overlay" /><Dialog.Content className="modal" onOpenAutoFocus={(event) => { opener.current = document.activeElement instanceof HTMLElement ? document.activeElement : null; const field = (event.target as HTMLElement).querySelector<HTMLElement>('form input, form textarea'); if (field) { event.preventDefault(); field.focus(); } }} onCloseAutoFocus={(event) => { event.preventDefault(); const element = opener.current; if (element?.isConnected && !element.hasAttribute('disabled') && element !== document.body) element.focus(); else { const main = document.getElementById('main'); main?.setAttribute('tabindex', '-1'); main?.focus(); } }} onEscapeKeyDown={(event) => { if (locked) event.preventDefault(); }} onPointerDownOutside={(event) => { if (locked) event.preventDefault(); }}>
    <Dialog.Title className="modal-title">{title}</Dialog.Title><Dialog.Description className="muted">{description}</Dialog.Description>
    {!locked && <Dialog.Close asChild><Button variant="ghost" size="icon" className="modal-close" aria-label={closeLabel}><X aria-hidden="true" /></Button></Dialog.Close>}{children}
  </Dialog.Content></Dialog.Portal></Dialog.Root>;
}
