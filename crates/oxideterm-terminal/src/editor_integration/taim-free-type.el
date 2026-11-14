;;; taim-free-type.el --- Taim terminal editor integration -*- lexical-binding: t; -*-

;; This adapter reports explicit Emacs/Evil editing state and installs bounded
;; operation keys used only after Taim receives a current heartbeat.

(defvar taim-free-type--last-state nil)
(defvar taim-free-type--heartbeat nil)

(defun taim-free-type--private-osc-available-p ()
  "Return non-nil only when private OSC is isolated to an Taim session."
  (let ((term-program (downcase (or (getenv "TERM_PROGRAM") "")))
        (lc-terminal (downcase (or (getenv "LC_TERMINAL") ""))))
    (and (= (length (or (getenv "TMUX") "")) 0)
         (= (length (or (getenv "STY") "")) 0)
         (= (length (or (getenv "ZELLIJ") "")) 0)
         (or (equal (getenv "TAIM_PRIVATE_OSC") "1")
             (equal term-program "taim")
             (equal lc-terminal "taim")))))

(defun taim-free-type--write-terminal (payload)
  "Write PAYLOAD only across an isolated Taim terminal boundary."
  (when (taim-free-type--private-osc-available-p)
    (send-string-to-terminal payload)))

(defun taim-free-type--mode-name ()
  (if (bound-and-true-p evil-local-mode)
      (pcase evil-state
        ('normal "normal")
        ('insert "insert")
        ('replace "replace")
        ('visual "visual")
        (_ "emacs"))
    "emacs"))

(defun taim-free-type--selection-name ()
  (if (use-region-p) "region" "none"))

(defun taim-free-type--state-payload (active)
  (format "\e]7719;v=3;kind=editor-state;app=emacs;mode=%s;selection=%s;caps=mouse,clipboard,edit;active=%d\a"
          (taim-free-type--mode-name)
          (taim-free-type--selection-name)
          (if active 1 0)))

(defun taim-free-type--emit-state (&optional force)
  (let ((payload (taim-free-type--state-payload t)))
    (when (or force (not (equal payload taim-free-type--last-state)))
      (setq taim-free-type--last-state payload)
      (taim-free-type--write-terminal payload))))

(defun taim-free-type--percent-encode (text)
  ;; Encode every UTF-8 byte so the OSC field grammar never depends on URI
  ;; libraries choosing which printable characters to preserve.
  (mapconcat (lambda (byte) (format "%%%02X" byte))
             (string-to-list (encode-coding-string text 'utf-8))
             ""))

(defun taim-free-type--emit-clipboard (operation text)
  (taim-free-type--write-terminal
   (format "\e]7719;v=3;kind=editor-clipboard;app=emacs;op=%s;data=%s\a"
           operation
           (taim-free-type--percent-encode text))))

(defun taim-free-type-copy-selection ()
  (interactive)
  (when (use-region-p)
    (let ((text (buffer-substring-no-properties
                 (region-beginning) (region-end))))
      (kill-new text)
      (taim-free-type--emit-clipboard "copy" text)))
  (taim-free-type--emit-state t))

(defun taim-free-type-cut-selection ()
  (interactive)
  (when (use-region-p)
    (let ((text (buffer-substring-no-properties
                 (region-beginning) (region-end))))
      (kill-region (region-beginning) (region-end))
      (taim-free-type--emit-clipboard "cut" text)))
  (taim-free-type--emit-state t))

(defun taim-free-type-prepare-paste ()
  (interactive)
  (when (use-region-p)
    (delete-region (region-beginning) (region-end)))
  (taim-free-type--emit-state t))

(defun taim-free-type-delete-selection ()
  (interactive)
  (when (use-region-p)
    (delete-region (region-beginning) (region-end)))
  (taim-free-type--emit-state t))

(defvar taim-free-type-mode-map
  (let ((map (make-sparse-keymap)))
    (define-key map [taim-free-type-copy]
                #'taim-free-type-copy-selection)
    (define-key map [taim-free-type-cut]
                #'taim-free-type-cut-selection)
    (define-key map [taim-free-type-paste]
                #'taim-free-type-prepare-paste)
    (define-key map [taim-free-type-delete]
                #'taim-free-type-delete-selection)
    map))

;;;###autoload
(define-minor-mode taim-free-type-mode
  "Expose explicit terminal editing state to Taim Free Type Mode."
  :global t
  :keymap taim-free-type-mode-map
  (if taim-free-type-mode
      (progn
        (define-key input-decode-map "\e[99;5~" [taim-free-type-copy])
        (define-key input-decode-map "\e[99;6~" [taim-free-type-cut])
        (define-key input-decode-map "\e[99;7~" [taim-free-type-paste])
        (define-key input-decode-map "\e[99;8~" [taim-free-type-delete])
        (when (fboundp 'xterm-mouse-mode)
          (xterm-mouse-mode 1))
        (add-hook 'post-command-hook #'taim-free-type--emit-state)
        (setq taim-free-type--heartbeat
              (run-at-time 0 1 #'taim-free-type--emit-state t)))
    (remove-hook 'post-command-hook #'taim-free-type--emit-state)
    (when (timerp taim-free-type--heartbeat)
      (cancel-timer taim-free-type--heartbeat))
    (setq taim-free-type--heartbeat nil)
    (taim-free-type--write-terminal (taim-free-type--state-payload nil))))

(add-hook 'kill-emacs-hook
          (lambda ()
            (when taim-free-type-mode
              (taim-free-type--write-terminal
               (taim-free-type--state-payload nil)))))

(provide 'taim-free-type)
;;; taim-free-type.el ends here
