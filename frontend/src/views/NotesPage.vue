<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { api } from '../api'

interface Note {
  id: number
  title: string
  content: string
  content_html: string
  created_at: string
  updated_at: string
}

interface Attachment {
  id: number
  note_id: number
  filename: string
  content_type: string
  size_bytes: number
  created_at: string
}

const router = useRouter()
const username = ref(localStorage.getItem('username') || '')
const notes = ref<Note[]>([])
const newTitle = ref('')
const newContent = ref('')
const searchQuery = ref('')
const loading = ref(false)
const editingId = ref<number | null>(null)
const editingContent = ref('')
const showNewForm = ref(false)

const attachments = ref<Record<number, Attachment[]>>({})
const blobUrls = ref<Record<number, string>>({})
const uploading = ref<Record<number, boolean>>({})

async function load() {
  loading.value = true
  try {
    const params = searchQuery.value.trim() ? { q: searchQuery.value } : {}
    const { data } = await api.get<Note[]>('/notes', { params })
    notes.value = data
    for (const note of data) {
      loadAttachments(note.id)
    }
  } finally {
    loading.value = false
  }
}

async function loadAttachments(noteId: number) {
  try {
    const { data } = await api.get<Attachment[]>(`/notes/${noteId}/attachments`)
    attachments.value[noteId] = data
    for (const att of data) {
      if (att.content_type.startsWith('image/') && !blobUrls.value[att.id]) {
        try {
          const res = await api.get(`/notes/${noteId}/attachments/${att.id}`, {
            responseType: 'blob',
          })
          blobUrls.value[att.id] = URL.createObjectURL(res.data)
        } catch (e) {
          console.warn('preview failed', att.id, e)
        }
      }
    }
  } catch {
    attachments.value[noteId] = []
  }
}

async function add() {
  const title = newTitle.value.trim()
  if (!title) return
  const { data } = await api.post<Note>('/notes', {
    title,
    content: newContent.value,
  })
  notes.value.unshift(data)
  attachments.value[data.id] = []
  newTitle.value = ''
  newContent.value = ''
  showNewForm.value = false
}

async function remove(id: number) {
  if (!confirm('删除这条笔记及其所有附件？')) return
  await api.delete(`/notes/${id}`)
  notes.value = notes.value.filter((n) => n.id !== id)
  for (const att of attachments.value[id] || []) {
    const url = blobUrls.value[att.id]
    if (url) {
      URL.revokeObjectURL(url)
      delete blobUrls.value[att.id]
    }
  }
  delete attachments.value[id]
}

function startEdit(note: Note) {
  editingId.value = note.id
  editingContent.value = note.content
}

async function saveEdit(id: number) {
  const { data } = await api.patch<Note>(`/notes/${id}`, {
    content: editingContent.value,
  })
  const idx = notes.value.findIndex((n) => n.id === id)
  if (idx !== -1) notes.value[idx] = data
  editingId.value = null
}

async function uploadFile(noteId: number, event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return

  uploading.value[noteId] = true
  try {
    const form = new FormData()
    form.append('file', file)
    const { data } = await api.post<Attachment>(
      `/notes/${noteId}/attachments`,
      form
    )
    if (!attachments.value[noteId]) attachments.value[noteId] = []
    attachments.value[noteId].unshift(data)

    if (data.content_type.startsWith('image/')) {
      const res = await api.get(`/notes/${noteId}/attachments/${data.id}`, {
        responseType: 'blob',
      })
      blobUrls.value[data.id] = URL.createObjectURL(res.data)
    }
  } catch (e: any) {
    alert('上传失败: ' + (e.response?.data?.error || e.message))
  } finally {
    uploading.value[noteId] = false
    input.value = ''
  }
}

async function deleteAttachment(noteId: number, attId: number) {
  await api.delete(`/notes/${noteId}/attachments/${attId}`)
  attachments.value[noteId] = (attachments.value[noteId] || []).filter(
    (a) => a.id !== attId
  )
  const url = blobUrls.value[attId]
  if (url) {
    URL.revokeObjectURL(url)
    delete blobUrls.value[attId]
  }
}

async function downloadAttachment(noteId: number, att: Attachment) {
  const res = await api.get(`/notes/${noteId}/attachments/${att.id}`, {
    responseType: 'blob',
  })
  const url = URL.createObjectURL(res.data)
  const a = document.createElement('a')
  a.href = url
  a.download = att.filename
  document.body.appendChild(a)
  a.click()
  document.body.removeChild(a)
  URL.revokeObjectURL(url)
}

function formatSize(bytes: number): string {
  if (bytes < 1024) return bytes + ' B'
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + ' KB'
  return (bytes / 1024 / 1024).toFixed(1) + ' MB'
}

function isImage(ct: string): boolean {
  return ct.startsWith('image/')
}

function logout() {
  localStorage.removeItem('token')
  localStorage.removeItem('username')
  router.push('/login')
}

onMounted(load)

onBeforeUnmount(() => {
  for (const url of Object.values(blobUrls.value)) {
    URL.revokeObjectURL(url)
  }
})
</script>

<template>
  <div class="app-shell">
    <header class="topbar">
      <div class="topbar-inner">
        <div class="brand">
          <div class="brand-logo">N</div>
          <span class="brand-name">Notes</span>
        </div>
        <div class="topbar-right">
          <span class="user-chip">
            <span class="avatar">{{ username.charAt(0).toUpperCase() }}</span>
            {{ username }}
          </span>
          <button class="btn btn-ghost" @click="logout">退出</button>
        </div>
      </div>
    </header>

    <main class="container">
      <div class="toolbar">
        <div class="search-wrapper">
          <svg class="search-icon" viewBox="0 0 20 20" fill="currentColor">
            <path
              fill-rule="evenodd"
              d="M8 4a4 4 0 100 8 4 4 0 000-8zM2 8a6 6 0 1110.89 3.476l4.817 4.817a1 1 0 01-1.414 1.414l-4.816-4.816A6 6 0 012 8z"
              clip-rule="evenodd"
            />
          </svg>
          <input
            v-model="searchQuery"
            @input="load"
            placeholder="搜索笔记..."
            class="search-input"
          />
        </div>
        <button class="btn btn-primary" @click="showNewForm = !showNewForm">
          {{ showNewForm ? '取消' : '+ 新建笔记' }}
        </button>
      </div>

      <transition name="slide">
        <div v-if="showNewForm" class="new-note-card card">
          <input
            v-model="newTitle"
            placeholder="标题"
            class="new-title-input"
          />
          <textarea
            v-model="newContent"
            rows="5"
            placeholder="内容（支持 Markdown）..."
            class="new-content-input"
          ></textarea>
          <div class="new-note-actions">
            <button class="btn btn-ghost" @click="showNewForm = false">取消</button>
            <button class="btn btn-primary" @click="add">保存</button>
          </div>
        </div>
      </transition>

      <p v-if="loading" class="state-text">加载中...</p>
      <div v-else-if="notes.length === 0" class="empty-state">
        <div class="empty-icon">📝</div>
        <h3>{{ searchQuery ? '没有匹配的笔记' : '还没有笔记' }}</h3>
        <p>{{ searchQuery ? '换个关键词试试' : '点击右上角"新建笔记"开始记录' }}</p>
      </div>

      <div v-else class="notes-list">
        <article v-for="note in notes" :key="note.id" class="note-card card">
          <div class="note-header">
            <h2 class="note-title">{{ note.title }}</h2>
            <div class="note-actions">
              <button class="icon-btn" @click="startEdit(note)" title="编辑">
                <svg viewBox="0 0 20 20" fill="currentColor" width="16" height="16">
                  <path
                    d="M13.586 3.586a2 2 0 112.828 2.828l-.793.793-2.828-2.828.793-.793zM11.379 5.793L3 14.172V17h2.828l8.38-8.379-2.83-2.828z"
                  />
                </svg>
              </button>
              <button
                class="icon-btn icon-btn-danger"
                @click="remove(note.id)"
                title="删除"
              >
                <svg viewBox="0 0 20 20" fill="currentColor" width="16" height="16">
                  <path
                    fill-rule="evenodd"
                    d="M9 2a1 1 0 00-.894.553L7.382 4H4a1 1 0 000 2v10a2 2 0 002 2h8a2 2 0 002-2V6a1 1 0 100-2h-3.382l-.724-1.447A1 1 0 0011 2H9zM7 8a1 1 0 012 0v6a1 1 0 11-2 0V8zm5-1a1 1 0 00-1 1v6a1 1 0 102 0V8a1 1 0 00-1-1z"
                    clip-rule="evenodd"
                  />
                </svg>
              </button>
            </div>
          </div>

          <div v-if="editingId === note.id" class="edit-area">
            <textarea
              v-model="editingContent"
              rows="8"
              placeholder="支持 Markdown..."
              class="edit-textarea"
            ></textarea>
            <div class="edit-actions">
              <button class="btn btn-ghost" @click="editingId = null">取消</button>
              <button class="btn btn-primary" @click="saveEdit(note.id)">保存</button>
            </div>
          </div>
          <div
            v-else-if="note.content_html"
            class="markdown-body"
            v-html="note.content_html"
          ></div>
          <p v-else class="no-content">（无内容）</p>

          <div class="attachments">
            <div class="att-toolbar">
              <label class="btn btn-ghost btn-sm upload-label">
                📎 {{ uploading[note.id] ? '上传中...' : '添加附件' }}
                <input
                  type="file"
                  @change="uploadFile(note.id, $event)"
                  :disabled="uploading[note.id]"
                  hidden
                />
              </label>
            </div>

            <div v-if="attachments[note.id]?.length" class="att-grid">
              <div
                v-for="att in attachments[note.id]"
                :key="att.id"
                class="att-item"
              >
                <div class="att-preview-wrap">
                  <img
                    v-if="isImage(att.content_type) && blobUrls[att.id]"
                    :src="blobUrls[att.id]"
                    class="att-preview"
                    :alt="att.filename"
                  />
                  <div v-else class="att-file-icon">📄</div>
                </div>
                <div class="att-body">
                  <div class="att-name" :title="att.filename">
                    {{ att.filename }}
                  </div>
                  <div class="att-meta">{{ formatSize(att.size_bytes) }}</div>
                </div>
                <div class="att-actions">
                  <button
                    class="icon-btn"
                    @click="downloadAttachment(note.id, att)"
                    title="下载"
                  >
                    <svg
                      viewBox="0 0 20 20"
                      fill="currentColor"
                      width="14"
                      height="14"
                    >
                      <path
                        fill-rule="evenodd"
                        d="M3 17a1 1 0 011-1h12a1 1 0 110 2H4a1 1 0 01-1-1zm3.293-7.707a1 1 0 011.414 0L9 10.586V3a1 1 0 112 0v7.586l1.293-1.293a1 1 0 111.414 1.414l-3 3a1 1 0 01-1.414 0l-3-3a1 1 0 010-1.414z"
                        clip-rule="evenodd"
                      />
                    </svg>
                  </button>
                  <button
                    class="icon-btn icon-btn-danger"
                    @click="deleteAttachment(note.id, att.id)"
                    title="删除"
                  >
                    <svg
                      viewBox="0 0 20 20"
                      fill="currentColor"
                      width="14"
                      height="14"
                    >
                      <path
                        fill-rule="evenodd"
                        d="M4.293 4.293a1 1 0 011.414 0L10 8.586l4.293-4.293a1 1 0 111.414 1.414L11.414 10l4.293 4.293a1 1 0 01-1.414 1.414L10 11.414l-4.293 4.293a1 1 0 01-1.414-1.414L8.586 10 4.293 5.707a1 1 0 010-1.414z"
                        clip-rule="evenodd"
                      />
                    </svg>
                  </button>
                </div>
              </div>
            </div>
          </div>
        </article>
      </div>
    </main>
  </div>
</template>

<style scoped>
.app-shell {
  min-height: 100vh;
  background: #f6f7f9;
}

.topbar {
  background: white;
  border-bottom: 1px solid #e5e7eb;
  position: sticky;
  top: 0;
  z-index: 10;
}

.topbar-inner {
  max-width: 900px;
  margin: 0 auto;
  padding: 0.75rem 1.5rem;
  display: flex;
  justify-content: space-between;
  align-items: center;
}

.brand {
  display: flex;
  align-items: center;
  gap: 0.6rem;
}

.brand-logo {
  width: 28px;
  height: 28px;
  background: #2563eb;
  color: white;
  border-radius: 7px;
  display: flex;
  align-items: center;
  justify-content: center;
  font-weight: 700;
  font-size: 0.85rem;
}

.brand-name {
  font-weight: 700;
  font-size: 1.05rem;
  color: #111827;
}

.topbar-right {
  display: flex;
  align-items: center;
  gap: 0.75rem;
}

.user-chip {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  font-size: 0.85rem;
  color: #374151;
}

.avatar {
  width: 26px;
  height: 26px;
  border-radius: 50%;
  background: #e0e7ff;
  color: #3730a3;
  display: flex;
  align-items: center;
  justify-content: center;
  font-weight: 600;
  font-size: 0.75rem;
}

.container {
  max-width: 900px;
  margin: 0 auto;
  padding: 1.5rem;
}

.toolbar {
  display: flex;
  gap: 0.75rem;
  margin-bottom: 1.5rem;
}

.search-wrapper {
  flex: 1;
  position: relative;
}

.search-icon {
  position: absolute;
  left: 0.85rem;
  top: 50%;
  transform: translateY(-50%);
  width: 16px;
  height: 16px;
  color: #9ca3af;
  pointer-events: none;
}

.search-input {
  width: 100%;
  padding: 0.6rem 0.75rem 0.6rem 2.4rem;
  border: 1px solid #e5e7eb;
  border-radius: 8px;
  font-size: 0.9rem;
  background: white;
  transition: all 0.15s;
  color: #111827;
}

.search-input:focus {
  outline: none;
  border-color: #2563eb;
  box-shadow: 0 0 0 3px rgba(37, 99, 235, 0.12);
}

.btn {
  padding: 0.55rem 1rem;
  border-radius: 8px;
  font-size: 0.9rem;
  font-weight: 500;
  cursor: pointer;
  border: 1px solid transparent;
  transition: all 0.15s;
  font-family: inherit;
}

.btn-primary {
  background: #2563eb;
  color: white;
}

.btn-primary:hover {
  background: #1d4ed8;
}

.btn-ghost {
  background: white;
  color: #374151;
  border-color: #e5e7eb;
}

.btn-ghost:hover {
  background: #f9fafb;
  border-color: #d1d5db;
}

.btn-sm {
  padding: 0.35rem 0.65rem;
  font-size: 0.82rem;
}

.card {
  background: white;
  border: 1px solid #e5e7eb;
  border-radius: 12px;
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.03);
}

.new-note-card {
  padding: 1.25rem;
  margin-bottom: 1.5rem;
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
}

.new-title-input {
  width: 100%;
  padding: 0.5rem 0;
  border: none;
  border-bottom: 1px solid #e5e7eb;
  font-size: 1.1rem;
  font-weight: 600;
  background: transparent;
  color: #111827;
  font-family: inherit;
}

.new-title-input:focus {
  outline: none;
  border-bottom-color: #2563eb;
}

.new-content-input {
  width: 100%;
  padding: 0.5rem;
  border: 1px solid #e5e7eb;
  border-radius: 8px;
  font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace;
  font-size: 0.85rem;
  resize: vertical;
  background: #f9fafb;
  color: #111827;
}

.new-content-input:focus {
  outline: none;
  border-color: #2563eb;
  background: white;
  box-shadow: 0 0 0 3px rgba(37, 99, 235, 0.12);
}

.new-note-actions {
  display: flex;
  justify-content: flex-end;
  gap: 0.5rem;
}

.state-text {
  color: #6b7280;
  text-align: center;
  padding: 2rem 0;
}

.empty-state {
  text-align: center;
  padding: 4rem 1rem;
  color: #6b7280;
}

.empty-icon {
  font-size: 3rem;
  margin-bottom: 1rem;
}

.empty-state h3 {
  margin: 0 0 0.5rem;
  color: #111827;
  font-size: 1.1rem;
}

.empty-state p {
  margin: 0;
  font-size: 0.9rem;
}

.notes-list {
  display: flex;
  flex-direction: column;
  gap: 1rem;
}

.note-card {
  padding: 1.25rem;
}

.note-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  margin-bottom: 0.75rem;
}

.note-title {
  margin: 0;
  font-size: 1.1rem;
  font-weight: 600;
  color: #111827;
}

.note-actions {
  display: flex;
  gap: 0.25rem;
  opacity: 0;
  transition: opacity 0.15s;
}

.note-card:hover .note-actions {
  opacity: 1;
}

.icon-btn {
  background: transparent;
  border: none;
  padding: 0.35rem;
  border-radius: 6px;
  cursor: pointer;
  color: #6b7280;
  display: flex;
  align-items: center;
  justify-content: center;
  transition: all 0.15s;
}

.icon-btn:hover {
  background: #f3f4f6;
  color: #374151;
}

.icon-btn-danger:hover {
  background: #fef2f2;
  color: #dc2626;
}

.edit-area {
  margin: 0.75rem 0;
}

.edit-textarea {
  width: 100%;
  padding: 0.75rem;
  border: 1px solid #e5e7eb;
  border-radius: 8px;
  font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace;
  font-size: 0.85rem;
  resize: vertical;
  background: #f9fafb;
  color: #111827;
}

.edit-textarea:focus {
  outline: none;
  border-color: #2563eb;
  background: white;
  box-shadow: 0 0 0 3px rgba(37, 99, 235, 0.12);
}

.edit-actions {
  display: flex;
  justify-content: flex-end;
  gap: 0.5rem;
  margin-top: 0.75rem;
}

.markdown-body {
  font-size: 0.92rem;
  line-height: 1.6;
  color: #374151;
}

.markdown-body :deep(h1) {
  font-size: 1.5rem;
  font-weight: 700;
  margin: 1rem 0 0.5rem;
  color: #111827;
}

.markdown-body :deep(h2) {
  font-size: 1.25rem;
  font-weight: 600;
  margin: 1rem 0 0.5rem;
  color: #111827;
}

.markdown-body :deep(h3) {
  font-size: 1.05rem;
  font-weight: 600;
  margin: 0.75rem 0 0.4rem;
  color: #111827;
}

.markdown-body :deep(p) {
  margin: 0.5rem 0;
}

.markdown-body :deep(ul),
.markdown-body :deep(ol) {
  margin: 0.5rem 0;
  padding-left: 1.5rem;
}

.markdown-body :deep(ul) {
  list-style: disc;
}

.markdown-body :deep(ol) {
  list-style: decimal;
}

.markdown-body :deep(code) {
  background: #f3f4f6;
  padding: 0.15rem 0.4rem;
  border-radius: 4px;
  font-size: 0.85em;
  font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace;
  color: #be185d;
}

.markdown-body :deep(pre) {
  background: #1f2937;
  color: #f9fafb;
  padding: 0.85rem;
  border-radius: 8px;
  overflow-x: auto;
  margin: 0.75rem 0;
  font-size: 0.85em;
}

.markdown-body :deep(pre code) {
  background: transparent;
  color: inherit;
  padding: 0;
}

.markdown-body :deep(a) {
  color: #2563eb;
  text-decoration: underline;
}

.markdown-body :deep(a:hover) {
  color: #1d4ed8;
}

.markdown-body :deep(blockquote) {
  border-left: 3px solid #e5e7eb;
  padding-left: 1rem;
  margin: 0.5rem 0;
  color: #6b7280;
}

.markdown-body :deep(table) {
  border-collapse: collapse;
  margin: 0.75rem 0;
  font-size: 0.9em;
}

.markdown-body :deep(th),
.markdown-body :deep(td) {
  border: 1px solid #e5e7eb;
  padding: 0.5rem 0.75rem;
  text-align: left;
}

.markdown-body :deep(th) {
  background: #f9fafb;
  font-weight: 600;
}

.no-content {
  color: #9ca3af;
  font-style: italic;
  margin: 0.5rem 0;
  font-size: 0.9rem;
}

.attachments {
  margin-top: 1rem;
  padding-top: 1rem;
  border-top: 1px solid #f3f4f6;
}

.att-toolbar {
  margin-bottom: 0.75rem;
}

.upload-label {
  cursor: pointer;
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
}

.att-grid {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
}

.att-item {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  padding: 0.6rem;
  background: #f9fafb;
  border-radius: 8px;
  border: 1px solid #f3f4f6;
}

.att-preview-wrap {
  width: 48px;
  height: 48px;
  border-radius: 6px;
  overflow: hidden;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  background: white;
  border: 1px solid #e5e7eb;
}

.att-preview {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.att-file-icon {
  font-size: 1.5rem;
}

.att-body {
  flex: 1;
  min-width: 0;
}

.att-name {
  font-size: 0.88rem;
  font-weight: 500;
  color: #111827;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.att-meta {
  font-size: 0.78rem;
  color: #9ca3af;
}

.att-actions {
  display: flex;
  gap: 0.15rem;
}

.slide-enter-active,
.slide-leave-active {
  transition: all 0.2s ease;
}

.slide-enter-from,
.slide-leave-to {
  opacity: 0;
  transform: translateY(-8px);
}

@media (max-width: 640px) {
  .topbar-inner {
    padding: 0.75rem 1rem;
  }
  .container {
    padding: 1rem;
  }
  .toolbar {
    flex-direction: column;
  }
  .new-title-input {
    font-size: 1rem;
  }
}
</style>