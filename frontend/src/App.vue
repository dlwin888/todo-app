<script setup lang="ts">
import { onMounted, ref } from 'vue'
import axios from 'axios'

interface Todo {
  id: number
  title: string
  done: boolean
  created_at: string
}

const todos = ref<Todo[]>([])
const newTitle = ref('')
const loading = ref(false)

async function load() {
  loading.value = true
  try {
    const { data } = await axios.get<Todo[]>('/api/todos')
    todos.value = data
  } finally {
    loading.value = false
  }
}

async function add() {
  const title = newTitle.value.trim()
  if (!title) return
  const { data } = await axios.post<Todo>('/api/todos', { title })
  todos.value.unshift(data)
  newTitle.value = ''
}

async function toggle(todo: Todo) {
  const { data } = await axios.patch<Todo>(`/api/todos/${todo.id}`, {
    done: !todo.done,
  })
  const idx = todos.value.findIndex((t) => t.id === todo.id)
  if (idx !== -1) todos.value[idx] = data
}

async function remove(id: number) {
  await axios.delete(`/api/todos/${id}`)
  todos.value = todos.value.filter((t) => t.id !== id)
}

onMounted(load)
</script>

<template>
  <main class="app">
    <h1>Todo</h1>

    <form @submit.prevent="add" class="add">
      <input v-model="newTitle" placeholder="Add a todo..." autofocus />
      <button type="submit">Add</button>
    </form>

    <p v-if="loading">Loading...</p>
    <p v-else-if="todos.length === 0" class="empty">Nothing here yet.</p>

    <ul v-else>
      <li v-for="todo in todos" :key="todo.id" :class="{ done: todo.done }">
        <label>
          <input type="checkbox" :checked="todo.done" @change="toggle(todo)" />
          <span>{{ todo.title }}</span>
        </label>
        <button @click="remove(todo.id)" class="del">×</button>
      </li>
    </ul>
  </main>
</template>

<style scoped>
.app { max-width: 480px; margin: 4rem auto; font-family: system-ui; padding: 0 1rem; }
.add { display: flex; gap: 0.5rem; margin-bottom: 1.5rem; }
.add input { flex: 1; padding: 0.5rem; font-size: 1rem; }
.add button { padding: 0.5rem 1rem; }
ul { list-style: none; padding: 0; }
li { display: flex; align-items: center; justify-content: space-between; padding: 0.5rem 0; border-bottom: 1px solid #eee; }
li.done span { text-decoration: line-through; color: #888; }
label { display: flex; gap: 0.5rem; align-items: center; cursor: pointer; }
.del { background: none; border: none; color: #c00; font-size: 1.25rem; cursor: pointer; }
.empty { color: #888; }
</style>