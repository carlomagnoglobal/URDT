;;; urdt_match.el --- Emacs regex engine for URDT -*- lexical-binding: t -*-

;; Run as a persistent helper:  emacs -Q --batch -l urdt_match.el
;;
;; Protocol: prints {"ready":true,"version":…} once started, then reads one JSON
;; request per line on stdin and prints one JSON reply per line:
;;   {"pattern","flags","target","timeoutMs","groupNames"?} -> {"isValid","error","matches","truncated"}
;;
;; Matching is `string-match' on the target string, as Lisp code does it. The
;; only flag is i (`case-fold-search'): Emacs's ^ and $ always match at line
;; breaks, its . never matches a newline, and it has no extended mode.
;; Emacs regex has no named groups: groupNames (from the translator) names
;; groups 1, 2, …; null skips one. Classes such as \w and [[:space:]] follow
;; the standard syntax table (what Fundamental mode starts from), not the
;; batch *scratch* buffer's Lisp table. Emacs counts characters; indexes are
;; reported in UTF-16 units like every other flavor. There is no time limit
;; inside Emacs, so the orchestrator's watchdog stops runaway matches.

;;; Code:

(require 'json)

;; UTF-8 on stdin and stdout, whatever the caller's locale.
(set-language-environment "UTF-8")
(setq locale-coding-system 'utf-8)
(set-keyboard-coding-system 'utf-8)
(set-terminal-coding-system 'utf-8)
(prefer-coding-system 'utf-8)

(defconst urdt-max-matches 10000)

(defun urdt-utf16-length (string start end)
  "UTF-16 units in STRING from START to END (characters)."
  (let ((units 0) (i start))
    (while (< i end)
      (setq units (+ units (if (> (aref string i) #xFFFF) 2 1)))
      (setq i (1+ i)))
    units))

(defun urdt-reply (object)
  (princ (json-serialize object))
  (terpri))

(defun urdt-invalid (message)
  (urdt-reply `((isValid . :false) (error . ((message . ,message) (index . :null)))
                (matches . []) (truncated . :false))))

(defun urdt-groups (target names)
  "Named groups of the current match, as an alist (NAMES names groups 1, 2, …)."
  (let ((groups nil) (n 1))
    (dolist (name names)
      (when (stringp name)
        (push (cons (intern name)
                    (if (match-beginning n) (substring target (match-beginning n) (match-end n)) :null))
              groups))
      (setq n (1+ n)))
    (or (nreverse groups) (make-hash-table))))

(defun urdt-handle (request)
  (let* ((pattern (gethash "pattern" request ""))
         (flags (gethash "flags" request ""))
         (target (gethash "target" request ""))
         (names (append (gethash "groupNames" request []) nil))
         (case-fold-search (and (string-search "i" flags) t))
         (start 0)
         (offset 0) ; UTF-16 units before `start'
         (matches nil)
         (count 0)
         (truncated nil))
    (condition-case err
        (progn
          (while (and (<= start (length target)) (string-match pattern target start))
            (if (= count urdt-max-matches)
                (setq truncated t start (1+ (length target)))
              (let* ((from (match-beginning 0))
                     (to (match-end 0))
                     (index (+ offset (urdt-utf16-length target start from))))
                (push `((value . ,(substring target from to)) (index . ,index)
                        (groups . ,(urdt-groups target names)))
                      matches)
                (setq count (1+ count))
                ;; After an empty match, step over one character.
                (let ((next (if (> to from) to (1+ to))))
                  (setq offset (+ index (urdt-utf16-length target from (min next (length target))))
                        start next)))))
          (urdt-reply `((isValid . t) (error . :null) (matches . ,(vconcat (nreverse matches)))
                        (truncated . ,(if truncated t :false)))))
      (invalid-regexp (urdt-invalid (cadr err)))
      (error (urdt-invalid (error-message-string err))))))

(urdt-reply `((ready . t) (version . ,(format "Emacs %s" emacs-version))))

(let (line)
  (while (setq line (condition-case nil (read-from-minibuffer "") (error nil)))
    (unless (string-empty-p (string-trim line))
      (condition-case err
          (with-syntax-table (standard-syntax-table)
            (urdt-handle (json-parse-string line)))
        (error (urdt-invalid (format "helper error: %s" (error-message-string err))))))))

;;; urdt_match.el ends here
