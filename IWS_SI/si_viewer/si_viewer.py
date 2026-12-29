"""IWS_SI/si_viewer/si_viewer.py

PySide6 desktop viewer for inspecting SI v4.0.0 corpora in IWS_SI/SI_construct. Read-only: all
data comes from si_store.py (SQLite `mode=ro`); edits belong to the C++ kernel `iws_si.exe`.

Layout: corpus tree (left) -> document list in book-index order with full-text search (middle)
-> tabs (right): Reader (per-section Markdown with clickable SI links), Facsimiles (Subsection
5.2 archive and its page images), Record (row fields, section history, processing runs), Corpus
(metadata and counts).

Run:  python IWS_SI\\si_viewer\\si_viewer.py [corpus key or path] [SI_ID]
"""

from __future__ import annotations

import sys
from pathlib import Path

from PySide6.QtCore import QSize, Qt, QUrl
from PySide6.QtGui import QAction, QDesktopServices, QFont, QImage, QKeySequence, QPixmap, QTextDocument
from PySide6.QtWidgets import (
    QAbstractItemView, QApplication, QCheckBox, QHBoxLayout, QHeaderView, QLabel, QLineEdit,
    QListWidget, QListWidgetItem, QMainWindow, QMessageBox, QPlainTextEdit, QScrollArea, QSplitter,
    QTableWidget, QTableWidgetItem, QTabWidget, QTextBrowser, QToolBar, QTreeWidget, QTreeWidgetItem,
    QVBoxLayout, QWidget,
)

sys.path.insert(0, str(Path(__file__).resolve().parent))
import si_store  # noqa: E402

ROLE = Qt.ItemDataRole.UserRole
FULL_DOCUMENT = "__full__"
SECTION_COLUMNS = [s[0] for s in si_store.SECTIONS if not s[4]]


def _table(headers: list[str]) -> QTableWidget:
    """Read-only, selectable table with stretched last column."""
    table = QTableWidget(0, len(headers))
    table.setHorizontalHeaderLabels(headers)
    table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
    table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
    table.horizontalHeader().setStretchLastSection(True)
    table.verticalHeader().setVisible(False)
    table.setWordWrap(True)
    return table


def _fill(table: QTableWidget, rows: list[tuple]) -> None:
    """Replace table contents; long values are shown truncated with the full text as tooltip."""
    table.setRowCount(len(rows))
    for r, row in enumerate(rows):
        for c, value in enumerate(row):
            text = "" if value is None else str(value)
            item = QTableWidgetItem(text if len(text) <= 400 else text[:400] + " ...")
            item.setToolTip(text[:4000])
            table.setItem(r, c, item)
    table.resizeColumnsToContents()


class LinkBrowser(QTextBrowser):
    """Markdown browser that hands every link to the main window instead of navigating itself."""

    def __init__(self, window: "ViewerWindow"):
        super().__init__()
        self.window = window
        self.setOpenLinks(False)
        self.setOpenExternalLinks(False)
        self.anchorClicked.connect(lambda url: self.window.follow_link(url.toString()))


class FacsimileBrowser(LinkBrowser):
    """Renders `source_facsimiles.md`, serving `![..](source_pages/pNNNN.png)` from the 5.2 ZIP."""

    def __init__(self, window: "ViewerWindow"):
        super().__init__(window)
        self.entries: dict[str, bytes] = {}

    def loadResource(self, kind, url):  # noqa: N802 (Qt override)
        data = self.entries.get(url.toString())
        if kind == QTextDocument.ResourceType.ImageResource and data is not None:
            image = QImage.fromData(data)
            width = max(400, self.viewport().width() - 30)
            if image.width() > width:
                image = image.scaledToWidth(width, Qt.TransformationMode.SmoothTransformation)
            return image
        return super().loadResource(kind, url)


class ViewerWindow(QMainWindow):
    """Main window: owns the open corpus, the current document and back/forward history."""

    def __init__(self):
        super().__init__()
        self.setWindowTitle("IWS SI Viewer (read-only, SI v4.0.0)")
        self.resize(1600, 950)
        self.corpora = si_store.list_corpora()
        self.corpus: si_store.Corpus | None = None
        self.row = None
        self.order: list[str] = []
        self.back: list[tuple[str, str]] = []
        self.forward: list[tuple[str, str]] = []
        self.facsimile = None
        self._build_toolbar()
        self._build_layout()
        self._load_corpus_tree()
        self.statusBar().showMessage(f"{len(self.corpora)} corpora under {si_store.SI_ROOT}")

    # ----- construction -------------------------------------------------------------------
    def _build_toolbar(self) -> None:
        bar = QToolBar("Navigation")
        bar.setIconSize(QSize(16, 16))
        self.addToolBar(bar)
        for text, shortcut, slot in [
            ("Back", QKeySequence.StandardKey.Back, self.go_back),
            ("Forward", QKeySequence.StandardKey.Forward, self.go_forward),
            ("Previous page", "Ctrl+Up", lambda: self.step(-1)),
            ("Next page", "Ctrl+Down", lambda: self.step(1)),
            ("Copy SI_ID", "Ctrl+Shift+C", self.copy_si_id),
            ("Open corpus folder", None, self.open_corpus_folder),
        ]:
            action = QAction(text, self)
            if shortcut:
                action.setShortcut(shortcut)
            action.triggered.connect(slot)
            bar.addAction(action)

    def _build_layout(self) -> None:
        # Left: corpus tree.
        self.corpus_tree = QTreeWidget()
        self.corpus_tree.setHeaderLabels(["Corpus", "Docs"])
        self.corpus_tree.header().setSectionResizeMode(0, QHeaderView.ResizeMode.Stretch)
        self.corpus_tree.itemClicked.connect(self._corpus_clicked)

        # Middle: filter / search and document list.
        self.filter_edit = QLineEdit(placeholderText="Filter titles ...")
        self.filter_edit.textChanged.connect(self._apply_filter)
        self.search_edit = QLineEdit(placeholderText="Full-text search (FTS5), Enter ...")
        self.search_edit.returnPressed.connect(self.run_search)
        self.search_all = QCheckBox("all corpora")
        search_row = QHBoxLayout()
        search_row.addWidget(self.search_edit)
        search_row.addWidget(self.search_all)
        self.doc_list = QTreeWidget()
        self.doc_list.setHeaderLabels(["Title", "SI_ID"])
        self.doc_list.header().setSectionResizeMode(0, QHeaderView.ResizeMode.Stretch)
        self.doc_list.setRootIsDecorated(False)
        self.doc_list.currentItemChanged.connect(self._document_selected)
        self.result_list = QListWidget()
        self.result_list.setWordWrap(True)
        self.result_list.itemActivated.connect(self._result_opened)
        self.result_list.itemClicked.connect(self._result_opened)
        self.doc_tabs = QTabWidget()
        self.doc_tabs.addTab(self.doc_list, "Documents")
        self.doc_tabs.addTab(self.result_list, "Search results")
        middle = QWidget()
        mid_layout = QVBoxLayout(middle)
        mid_layout.setContentsMargins(0, 0, 0, 0)
        mid_layout.addWidget(self.filter_edit)
        mid_layout.addLayout(search_row)
        mid_layout.addWidget(self.doc_tabs)

        # Right: document tabs.
        self.header = QLabel()
        self.header.setWordWrap(True)
        self.header.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        font = self.header.font()
        font.setPointSize(font.pointSize() + 2)
        font.setBold(True)
        self.header.setFont(font)
        self.section_list = QListWidget()
        self.section_list.currentItemChanged.connect(self._section_selected)
        self.reader = LinkBrowser(self)
        self.raw_toggle = QCheckBox("Raw Markdown")
        self.raw_toggle.toggled.connect(lambda _: self._section_selected(self.section_list.currentItem()))
        self.raw_view = QPlainTextEdit(readOnly=True)
        self.raw_view.setFont(QFont("Consolas", 10))
        self.raw_view.hide()
        reader_right = QWidget()
        rr = QVBoxLayout(reader_right)
        rr.setContentsMargins(0, 0, 0, 0)
        rr.addWidget(self.raw_toggle)
        rr.addWidget(self.reader)
        rr.addWidget(self.raw_view)
        reader_split = QSplitter()
        reader_split.addWidget(self.section_list)
        reader_split.addWidget(reader_right)
        reader_split.setSizes([260, 900])

        self.fac_list = QListWidget()
        self.fac_list.currentItemChanged.connect(self._facsimile_entry_selected)
        self.fac_browser = FacsimileBrowser(self)
        self.fac_image = QLabel(alignment=Qt.AlignmentFlag.AlignTop | Qt.AlignmentFlag.AlignHCenter)
        self.fac_scroll = QScrollArea()
        self.fac_scroll.setWidget(self.fac_image)
        self.fac_scroll.setWidgetResizable(True)
        self.fac_scroll.hide()
        fac_right = QWidget()
        fr = QVBoxLayout(fac_right)
        fr.setContentsMargins(0, 0, 0, 0)
        fr.addWidget(self.fac_browser)
        fr.addWidget(self.fac_scroll)
        fac_split = QSplitter()
        fac_split.addWidget(self.fac_list)
        fac_split.addWidget(fac_right)
        fac_split.setSizes([260, 900])

        self.record_table = _table(["Field", "Value"])
        self.history_table = _table(["Section", "Created", "Previous value"])
        self.runs_table = _table(["Run", "Created", "Summary"])
        record = QSplitter(Qt.Orientation.Vertical)
        for title, widget in [("Row fields", self.record_table), ("Section history", self.history_table),
                              ("Processing runs", self.runs_table)]:
            box = QWidget()
            layout = QVBoxLayout(box)
            layout.setContentsMargins(0, 0, 0, 0)
            layout.addWidget(QLabel(f"<b>{title}</b>"))
            layout.addWidget(widget)
            record.addWidget(box)

        self.corpus_table = _table(["Key", "Value"])

        self.tabs = QTabWidget()
        self.tabs.addTab(reader_split, "Reader")
        self.tabs.addTab(fac_split, "Facsimiles (5.2)")
        self.tabs.addTab(record, "Record")
        self.tabs.addTab(self.corpus_table, "Corpus")
        right = QWidget()
        rl = QVBoxLayout(right)
        rl.setContentsMargins(0, 0, 0, 0)
        rl.addWidget(self.header)
        rl.addWidget(self.tabs)

        split = QSplitter()
        split.addWidget(self.corpus_tree)
        split.addWidget(middle)
        split.addWidget(right)
        split.setSizes([260, 420, 920])
        self.setCentralWidget(split)

    def _load_corpus_tree(self) -> None:
        """Group corpus keys by folder (`SI_construct/_CFA/L1_V1` -> _CFA > L1_V1)."""
        self.corpus_tree.clear()
        nodes: dict[str, QTreeWidgetItem] = {}
        for info in self.corpora:
            parts = info.key.split("/")[1:] if info.key.startswith("SI_construct/") else [info.key]
            parent = None
            for depth, part in enumerate(parts):
                path = "/".join(parts[: depth + 1])
                node = nodes.get(path)
                if node is None:
                    node = QTreeWidgetItem([part, ""])
                    (parent.addChild(node) if parent else self.corpus_tree.addTopLevelItem(node))
                    nodes[path] = node
                parent = node
            parent.setData(0, ROLE, info.key)
            parent.setText(1, "" if info.document_count is None else str(info.document_count))
            parent.setToolTip(0, f"{info.key}\n{info.path}" + ("" if info.registered else "\n(not in file map)"))
        self.corpus_tree.expandAll()
        self.corpus_tree.resizeColumnToContents(1)

    # ----- corpus and documents -----------------------------------------------------------
    def _corpus_clicked(self, item: QTreeWidgetItem) -> None:
        key = item.data(0, ROLE)
        if key:
            self.open_corpus(key)

    def open_corpus(self, key: str) -> bool:
        """Open a corpus by file-map key or by path; fills the document list and Corpus tab."""
        if self.corpus and self.corpus.info.key == key:
            return True
        info = next((c for c in self.corpora if c.key == key or str(c.path) == key
                     or str(c.path.parent) == key), None)
        if info is None:
            path = Path(key)
            if path.is_dir():
                path = path / "corpus.sqlite"
            if not path.is_file():
                self.statusBar().showMessage(f"Unknown corpus: {key}")
                return False
            info = si_store.CorpusInfo(str(path.parent), path.resolve(), path.parent.name, False)
        if self.corpus:
            self.corpus.close()
        self.corpus = si_store.Corpus(info)
        docs = self.corpus.documents()
        self.order = [d.si_id for d in docs]
        self.doc_list.blockSignals(True)
        self.doc_list.clear()
        for doc in docs:
            label = ("[Book index] " if doc.is_book_index else "") + doc.title
            item = QTreeWidgetItem(["    " * doc.depth + label, doc.si_id])
            item.setData(0, ROLE, doc.si_id)
            item.setToolTip(0, doc.title_path or doc.title)
            if doc.is_book_index:
                font = item.font(0)
                font.setBold(True)
                item.setFont(0, font)
            self.doc_list.addTopLevelItem(item)
        self.doc_list.blockSignals(False)
        self._apply_filter(self.filter_edit.text())
        _fill(self.corpus_table, [("corpus key", info.key), ("path", info.path),
                                  ("registered in file map", info.registered),
                                  ("assets directory (resolved)", self.corpus.assets_directory())]
              + list(self.corpus.metadata.items()) + self.corpus.statistics())
        self.doc_tabs.setCurrentWidget(self.doc_list)
        self.statusBar().showMessage(f"{info.key}: {len(docs)} documents ({info.path})")
        self._select_tree_corpus(info.key)
        return True

    def _select_tree_corpus(self, key: str) -> None:
        it = self.corpus_tree.findItems("*", Qt.MatchFlag.MatchWildcard | Qt.MatchFlag.MatchRecursive)
        for item in it:
            if item.data(0, ROLE) == key:
                self.corpus_tree.setCurrentItem(item)
                return

    def _apply_filter(self, text: str) -> None:
        needle = text.strip().lower()
        for i in range(self.doc_list.topLevelItemCount()):
            item = self.doc_list.topLevelItem(i)
            hit = not needle or needle in item.text(0).lower() or needle in item.text(1).lower()
            item.setHidden(not hit)

    def _document_selected(self, current: QTreeWidgetItem | None, _previous=None) -> None:
        if current is not None:
            self.show_document(current.data(0, ROLE))

    def run_search(self) -> None:
        """FTS5 search in the open corpus, or across all corpora when the box is ticked."""
        query = self.search_edit.text().strip()
        if not query:
            return
        targets = self.corpora if self.search_all.isChecked() else (
            [self.corpus.info] if self.corpus else [])
        self.result_list.clear()
        total = 0
        for info in targets:
            corpus = self.corpus if self.corpus and info.key == self.corpus.info.key else si_store.Corpus(info)
            try:
                hits = corpus.search(query, 50 if len(targets) > 1 else 300)
            finally:
                if corpus is not self.corpus:
                    corpus.close()
            for si_id, title, snippet in hits:
                text = f"{title}\n{snippet}" if snippet else title
                if len(targets) > 1:
                    text = f"[{info.key}] {text}"
                item = QListWidgetItem(text)
                item.setData(ROLE, (info.key, si_id))
                item.setToolTip(si_id)
                self.result_list.addItem(item)
                total += 1
        self.doc_tabs.setCurrentWidget(self.result_list)
        self.statusBar().showMessage(f"{total} hits for {query!r}")

    def _result_opened(self, item: QListWidgetItem) -> None:
        key, si_id = item.data(ROLE)
        self.navigate(key, si_id)

    # ----- document display ---------------------------------------------------------------
    def navigate(self, key: str, si_id: str, record: bool = True) -> None:
        """Open (corpus, document) and push the previous one on the back stack."""
        if record and self.row is not None and self.corpus:
            current = (self.corpus.info.key, self.row["SI_ID"])
            if current != (key, si_id):
                self.back.append(current)
                self.forward.clear()
        if self.open_corpus(key):
            self._select_document_item(si_id)
            self.show_document(si_id, record=False)

    def _select_document_item(self, si_id: str) -> None:
        self.doc_list.blockSignals(True)
        for i in range(self.doc_list.topLevelItemCount()):
            item = self.doc_list.topLevelItem(i)
            if item.data(0, ROLE) == si_id:
                self.doc_list.setCurrentItem(item)
                self.doc_list.scrollToItem(item)
                break
        self.doc_list.blockSignals(False)

    def show_document(self, si_id: str, record: bool = True) -> None:
        if not self.corpus:
            return
        if record and self.row is not None and self.row["SI_ID"] != si_id:
            self.back.append((self.corpus.info.key, self.row["SI_ID"]))
            self.forward.clear()
        row = self.corpus.document(si_id)
        if row is None:
            self.statusBar().showMessage(f"{si_id} is not in {self.corpus.info.key}")
            return
        self.row = row
        lines = [l.strip() for l in row["SI_Section_1_1"].splitlines() if l.strip()]
        subtitle = lines[1] if len(lines) > 1 else ""
        self.header.setText(f"{lines[0] if lines else si_id}<br><span style='font-weight:normal;"
                            f"font-size:small'>{subtitle}<br>{si_id}</span>")
        current_section = self.section_list.currentItem().data(ROLE) if self.section_list.currentItem() else None
        self.section_list.blockSignals(True)
        self.section_list.clear()
        full = QListWidgetItem("Full document")
        full.setData(ROLE, FULL_DOCUMENT)
        self.section_list.addItem(full)
        for column, number, heading, _depth, is_blob in si_store.SECTIONS:
            value = row[column]
            size = len(value or b"") if is_blob else len((value or "").strip())
            label = f"{number}  {heading}" + ("" if size else "  (empty)")
            if is_blob and size:
                label += f"  [{size // 1024} KiB ZIP]"
            item = QListWidgetItem(("    " if number.count(".") else "") + label)
            item.setData(ROLE, column)
            if not size:
                item.setForeground(Qt.GlobalColor.gray)
            self.section_list.addItem(item)
        self.section_list.blockSignals(False)
        target = 0
        for i in range(self.section_list.count()):
            if self.section_list.item(i).data(ROLE) == current_section:
                target = i
        self.section_list.setCurrentRow(target)
        self._show_facsimiles(row)
        self._show_record(row)
        position = self.order.index(si_id) + 1 if si_id in self.order else 0
        self.statusBar().showMessage(f"{self.corpus.info.key}  |  page {position}/{len(self.order)}  |  {si_id}")

    def _section_selected(self, item: QListWidgetItem | None, _previous=None) -> None:
        if item is None or self.row is None:
            return
        column = item.data(ROLE)
        if column == "SI_Section_5_2":
            self.tabs.setCurrentIndex(1)
            text = ("Subsection 5.2 is a ZIP BLOB; see the Facsimiles tab." if self.row[column]
                    else "No Subsection 5.2 facsimile archive.")
            self.reader.setMarkdown(text)
            self.raw_view.setPlainText(text)
            return
        markdown = si_store.document_markdown(self.row, None if column == FULL_DOCUMENT else [column])
        raw = self.raw_toggle.isChecked()
        self.reader.setVisible(not raw)
        self.raw_view.setVisible(raw)
        if raw:
            self.raw_view.setPlainText(markdown)
        else:
            self.reader.setMarkdown(markdown)

    def _show_facsimiles(self, row) -> None:
        self.fac_list.clear()
        try:
            self.facsimile = si_store.facsimiles(row["SI_Section_5_2"])
        except Exception as error:  # a damaged archive must not take the viewer down
            self.facsimile = None
            self.fac_browser.setPlainText(f"Cannot read Subsection 5.2 archive: {error}")
            return
        self.tabs.setTabText(1, "Facsimiles (5.2)" + (f" [{len(self.facsimile.entries)}]" if self.facsimile else ""))
        if not self.facsimile:
            self.fac_browser.entries = {}
            self.fac_browser.setMarkdown("*No Subsection 5.2 facsimile archive for this document.*")
            self.fac_scroll.hide()
            self.fac_browser.show()
            return
        self.fac_browser.entries = self.facsimile.entries
        for name, data in self.facsimile.entries.items():
            item = QListWidgetItem(f"{name}  ({len(data) // 1024} KiB)")
            item.setData(ROLE, name)
            self.fac_list.addItem(item)
        self.fac_list.setCurrentRow(0)

    def _facsimile_entry_selected(self, item: QListWidgetItem | None, _previous=None) -> None:
        if item is None or not self.facsimile:
            return
        name = item.data(ROLE)
        data = self.facsimile.entries[name]
        if name.lower().endswith(".md"):
            self.fac_scroll.hide()
            self.fac_browser.show()
            self.fac_browser.setMarkdown(data.decode("utf-8", "replace"))
        elif name.lower().endswith((".png", ".jpg", ".jpeg", ".gif", ".bmp")):
            pixmap = QPixmap()
            pixmap.loadFromData(data)
            self.fac_image.setPixmap(pixmap)
            self.fac_browser.hide()
            self.fac_scroll.show()
        else:
            self.fac_scroll.hide()
            self.fac_browser.show()
            self.fac_browser.setPlainText(data[:200000].decode("utf-8", "replace"))

    def _show_record(self, row) -> None:
        fields = []
        for key in row.keys():
            value = row[key]
            if key == "SI_Section_5_2":
                value = f"<BLOB {len(value)} bytes>" if value else "NULL"
            elif key == "original_markdown":
                value = f"<{len(value)} characters>" if value else ""
            fields.append((key, value))
        _fill(self.record_table, fields)
        _fill(self.history_table, [tuple(r) for r in self.corpus.section_history(row["SI_ID"])])
        _fill(self.runs_table, [tuple(r) for r in self.corpus.processing_runs(row["SI_ID"])])

    # ----- links and navigation -----------------------------------------------------------
    def follow_link(self, href: str) -> None:
        """SI document links open in the viewer; web links and asset files open externally."""
        if href.startswith(("http://", "https://", "mailto:")):
            QDesktopServices.openUrl(QUrl(href))
            return
        if href.startswith("#"):
            self.reader.scrollToAnchor(href[1:])
            return
        si_id = si_store.si_id_from_href(href)
        if si_id and self.corpus:
            if self.corpus.has_document(si_id):
                self.navigate(self.corpus.info.key, si_id)
                return
            other = si_store.find_corpus_for(si_id, self.corpora)
            if other:
                self.navigate(other.key, si_id)
                return
            self.statusBar().showMessage(f"Linked document not found in any corpus: {si_id}")
            return
        path = self._resolve_file(href)
        if path:
            QDesktopServices.openUrl(QUrl.fromLocalFile(str(path)))
            self.statusBar().showMessage(f"Opened {path}")
        else:
            self.statusBar().showMessage(f"Cannot resolve link: {href}")

    def _resolve_file(self, href: str) -> Path | None:
        """Resolve an asset link against the corpus folder, its assets directory, then IWS_SI/Assets."""
        rel = QUrl.fromPercentEncoding(href.split("#", 1)[0].encode()).replace("\\", "/")
        if not rel:
            return None
        bases = [self.corpus.directory] if self.corpus else []
        assets = self.corpus.assets_directory() if self.corpus else None
        if assets:
            bases.append(assets)
        bases.append(si_store.SI_ROOT / "Assets")
        stripped = "/".join(p for p in rel.split("/") if p not in ("..", "."))
        for base in bases:
            for candidate in (base / rel, base / stripped):
                if candidate.exists():
                    return candidate.resolve()
        return None

    def go_back(self) -> None:
        if self.back and self.corpus and self.row is not None:
            self.forward.append((self.corpus.info.key, self.row["SI_ID"]))
            self.navigate(*self.back.pop(), record=False)

    def go_forward(self) -> None:
        if self.forward and self.corpus and self.row is not None:
            self.back.append((self.corpus.info.key, self.row["SI_ID"]))
            self.navigate(*self.forward.pop(), record=False)

    def step(self, delta: int) -> None:
        """Previous/next page in book-index order (the order of the document list)."""
        if not self.order or self.row is None:
            return
        index = self.order.index(self.row["SI_ID"]) if self.row["SI_ID"] in self.order else -1
        target = index + delta
        if 0 <= target < len(self.order):
            self.navigate(self.corpus.info.key, self.order[target])

    def copy_si_id(self) -> None:
        if self.row is not None:
            QApplication.clipboard().setText(self.row["SI_ID"])
            self.statusBar().showMessage(f"Copied {self.row['SI_ID']}")

    def open_corpus_folder(self) -> None:
        if self.corpus:
            QDesktopServices.openUrl(QUrl.fromLocalFile(str(self.corpus.directory)))


def main(argv: list[str]) -> int:
    app = QApplication(argv[:1])
    window = ViewerWindow()
    if not window.corpora:
        QMessageBox.warning(window, "SI viewer", f"No corpus.sqlite found under {si_store.CONSTRUCT_DIR}")
    window.show()
    if len(argv) > 1:
        if window.open_corpus(argv[1]) and len(argv) > 2:
            window.navigate(window.corpus.info.key, argv[2])
    elif window.corpora:
        window.open_corpus(window.corpora[0].key)
    return app.exec()


if __name__ == "__main__":
    sys.exit(main(sys.argv))
