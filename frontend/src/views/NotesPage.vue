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
const searchQuery = ref('')
const loading = ref(false)
const editingId = ref<number | null>(null)
const editingContent = ref('')

// note_id -> Attachment[]
const attachments = ref<Record<number, Attachment[]>>({})
// attachment_id -> blob URL（图片预览用）
const blobUrls = ref<Record<number, string>>({})
// note_id -> 上传中？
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
    // 图片附件预加载 blob 用于预览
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
  const { data } = await api.post<Note>('/notes', { title, content: '' })
  notes.value.unshift(data)
  attachments.value[data.id] = []
  newTitle.value = ''
}

async function remove(id: number) {
  if (!confirm('删除这条笔记及其所有附件？')) return
  await api.delete(`/notes/${id}`)
  notes.value = notes.value.filter((n) => n.id !== id)
  // 清理该笔记附件的 blob URL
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

    // 新上传的图片立即生成预览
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
  <main class="notes">
    <header>
      <h1>我的笔记</h1>
      <div>
        <span class="user">{{ username }}</span>
        <button @click="logout">退出</button>
      </div>
    </header>

    <input
      v-model="searchQuery"
      @input="load"
      placeholder="搜索标题或内容..."
      class="search"
    />

    <form @submit.prevent="add" class="add">
      <input v-model="newTitle" placeholder="新笔记标题..." autofocus />
      <button type="submit">新建</button>
    </form>

    <p v-if="loading">加载中...</p>
    <p v-else-if="notes.length === 0" class="empty">
      {{ searchQuery ? '没有匹配的笔记' : '还没有笔记，先建一条吧' }}
    </p>

    <ul v-else>
      <li v-for="note in notes" :key="note.id">
        <div class="row">
          <strong>{{ note.title }}</strong>
          <div>
            <button @click="startEdit(note)">编辑</button>
            <button @click="remove(note.id)" class="del">删除</button>
          </div>
        </div>

        <div v-if="editingId === note.id" class="edit">
          <textarea
            v-model="editingContent"
            rows="6"
            placeholder="支持 Markdown..."
          ></textarea>
          <div class="edit-actions">
            <button @click="saveEdit(note.id)">保存</button>
            <button @click="editingId = null" class="cancel">取消</button>
          </div>
        </div>
        <div
          v-else-if="note.content_html"
          class="content"
          v-html="note.content_html"
        ></div>
        <p v-else class="no-content">（无内容）</p>

        <!-- 附件区 -->
        <div class="attachments">
          <div class="att-header">
            <label class="upload-btn">
              {{ uploading[note.id] ? '上传中...' : '添加附件' }}
              <input
                type="file"
                @change="uploadFile(note.id, $event)"
                :disabled="uploading[note.id]"
                hidden
              />
            </label>
          </div>

          <div v-if="attachments[note.id]?.length" class="att-list">
            <div v-for="att in attachments[note.id]" :key="att.id" class="att">
              <img
                v-if="isImage(att.content_type) && blobUrls[att.id]"
                :src="blobUrls[att.id]"
                class="att-preview"
                :alt="att.filename"
              />
              <div class="att-info">
                <span class="att-name">{{ att.filename }}</span>
                <span class="att-meta">{{ formatSize(att.size_bytes) }}</span>
              </div>
              <div class="att-actions">
                <button @click="downloadAttachment(note.id, att)" class="link-btn">
                  下载
                </button>
                <button @click="deleteAttachment(note.id, att.id)" class="del">
                  删除
                </button>
              </div>
            </div>
          </div>
        </div>
      </li>
    </ul>
  </main>
</template>

<style scoped>
.notes {
  max-width: 720px;
  margin: 2rem auto;
  font-family: system-ui;
  padding: 0 1rem;
}
header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  margin-bottom: 1.5rem;
}
header .user {
  margin-right: 0.75rem;
  color: #555;
}
.search {
  width: 100%;
  padding: 0.5rem;
  margin-bottom: 1rem;
  font-size: 0.95rem;
  box-sizing: border-box;
}
.add {
  display: flex;
  gap: 0.5rem;
  margin-bottom: 1.5rem;
}
.add input {
  flex: 1;
  padding: 0.5rem;
  font-size: 1rem;
}
.add button {
  padding: 0.5rem 1rem;
  cursor: pointer;
}
ul {
  list-style: none;
  padding: 0;
}
li {
  padding: 0.75rem 0;
  border-bottom: 1px solid #eee;
}
.row {
  display: flex;
  justify-content: space-between;
  align-items: center;
}
.row button {
  cursor: pointer;
  margin-left: 0.25rem;
}
.content {
  margin: 0.5rem 0;
  line-height: 1.6;
}
.content :deep(h1) {
  font-size: 1.4rem;
  margin: 0.5rem 0;
}
.content :deep(h2) {
  font-size: 1.2rem;
  margin: 0.5rem 0;
}
.content :deep(h3) {
  font-size: 1.05rem;
  margin: 0.5rem 0;
}
.content :deep(code) {
  background: #f4f4f4;
  padding: 0.1rem 0.3rem;
  border-radius: 3px;
  font-size: 0.9em;
}
.content :deep(pre) {
  background: #f4f4f4;
  padding: 0.75rem;
  border-radius: 4px;
  overflow-x: auto;
}
.content :deep(a) {
  color: #0366d6;
}
.content :deep(ul) {
  list-style: disc;
  padding-left: 1.5rem;
}
.content :deep(ol) {
  list-style: decimal;
  padding-left: 1.5rem;
}
.content :deep(table) {
  border-collapse: collapse;
  margin: 0.5rem 0;
}
.content :deep(th),
.content :deep(td) {
  border: 1px solid #ccc;
  padding: 0.4rem 0.6rem;
}
.no-content {
  color: #888;
  margin: 0.5rem 0;
  font-style: italic;
}
.edit {
  margin: 0.5rem 0;
}
.edit textarea {
  width: 100%;
  font-family: ui-monospace, monospace;
  font-size: 0.95rem;
  padding: 0.5rem;
  box-sizing: border-box;
}
.edit-actions {
  margin-top: 0.5rem;
  display: flex;
  gap: 0.5rem;
}
.edit-actions button {
  cursor: pointer;
}
.cancel {
  color: #666;
}
.attachments {
  margin-top: 0.75rem;
}
.att-header {
  margin-bottom: 0.5rem;
}
.upload-btn {
  display: inline-block;
  padding: 0.35rem 0.75rem;
  background: #f0f0f0;
  border: 1px solid #ccc;
  border-radius: 4px;
  cursor: pointer;
  font-size: 0.85rem;
}
.upload-btn:hover {
  background: #e8e8e8;
}
.att-list {
  display: flex;
  flex-direction: column;
  gap: 0.4rem;
}
.att {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  padding: 0.4rem;
  background: #f9f9f9;
  border-radius: 4px;
}
.att-preview {
  max-width: 80px;
  max-height: 80px;
  border-radius: 4px;
  object-fit: cover;
}
.att-info {
  flex: 1;
  display: flex;
  flex-direction: column;
  min-width: 0;
}
.att-name {
  font-size: 0.9rem;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.att-meta {
  font-size: 0.75rem;
  color: #888;
}
.att-actions {
  display: flex;
  gap: 0.25rem;
}
.att-actions button {
  cursor: pointer;
  font-size: 0.85rem;
}
.link-btn {
  background: none;
  border: none;
  color: #0366d6;
  text-decoration: underline;
  padding: 0.25rem;
}
.del {
  color: #c00;
  background: none;
  border: none;
  cursor: pointer;
}
.empty {
  color: #888;
}
</style>