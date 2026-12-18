<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { api } from '../api'

interface Note {
  id: number
  title: string
  content: string
  created_at: string
  updated_at: string
}

const router = useRouter()
const username = ref(localStorage.getItem('username') || '')
const notes = ref<Note[]>([])
const newTitle = ref('')
const editingId = ref<number | null>(null)
const editingContent = ref('')
const loading = ref(false)

async function load() {
  loading.value = true
  try {
    const { data } = await api.get<Note[]>('/notes')
    notes.value = data
  } finally {
    loading.value = false
  }
}

async function add() {
  const title = newTitle.value.trim()
  if (!title) return
  const { data } = await api.post<Note>('/notes', { title, content: '' })
  notes.value.unshift(data)
  newTitle.value = ''
}

async function remove(id: number) {
  await api.delete(`/notes/${id}`)
  notes.value = notes.value.filter((n) => n.id !== id)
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

function logout() {
  localStorage.removeItem('token')
  localStorage.removeItem('username')
  router.push('/login')
}

onMounted(load)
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

    <form @submit.prevent="add" class="add">
      <input v-model="newTitle" placeholder="新笔记标题..." autofocus />
      <button type="submit">新建</button>
    </form>

    <p v-if="loading">加载中...</p>
    <p v-else-if="notes.length === 0" class="empty">还没有笔记，先建一条吧</p>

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
          <textarea v-model="editingContent" rows="4" placeholder="内容..."></textarea>
          <button @click="saveEdit(note.id)">保存</button>
        </div>
        <p v-else class="content">{{ note.content || '（无内容）' }}</p>
      </li>
    </ul>
  </main>
</template>

<style scoped>
.notes { max-width: 640px; margin: 2rem auto; font-family: system-ui; padding: 0 1rem; }
header { display: flex; justify-content: space-between; align-items: center; margin-bottom: 1.5rem; }
header .user { margin-right: 0.75rem; color: #555; }
.add { display: flex; gap: 0.5rem; margin-bottom: 1.5rem; }
.add input { flex: 1; padding: 0.5rem; font-size: 1rem; }
.add button { padding: 0.5rem 1rem; }
ul { list-style: none; padding: 0; }
li { padding: 0.75rem 0; border-bottom: 1px solid #eee; }
.row { display: flex; justify-content: space-between; align-items: center; }
.content { color: #555; margin: 0.5rem 0 0; white-space: pre-wrap; }
.edit { margin-top: 0.5rem; }
.edit textarea { width: 100%; font-family: inherit; font-size: 0.95rem; padding: 0.5rem; }
.del { color: #c00; }
.empty { color: #888; }
</style>