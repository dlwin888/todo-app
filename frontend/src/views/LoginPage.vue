<script setup lang="ts">
import { ref } from 'vue'
import { useRouter } from 'vue-router'
import { api } from '../api'

const router = useRouter()
const mode = ref<'login' | 'register'>('login')
const username = ref('')
const password = ref('')
const error = ref('')
const loading = ref(false)

async function submit() {
  error.value = ''
  loading.value = true
  try {
    const { data } = await api.post(`/auth/${mode.value}`, {
      username: username.value,
      password: password.value,
    })
    localStorage.setItem('token', data.token)
    localStorage.setItem('username', data.username)
    router.push('/notes')
  } catch (e: any) {
    error.value = e.response?.data?.error || '请求失败'
  } finally {
    loading.value = false
  }
}
</script>

<template>
  <main class="login">
    <h1>{{ mode === 'login' ? '登录' : '注册' }}</h1>
    <form @submit.prevent="submit">
      <input v-model="username" placeholder="用户名" autocomplete="username" />
      <input
        v-model="password"
        type="password"
        placeholder="密码（至少 6 位）"
        autocomplete="current-password"
      />
      <button type="submit" :disabled="loading">
        {{ loading ? '...' : mode === 'login' ? '登录' : '注册' }}
      </button>
    </form>
    <p v-if="error" class="err">{{ error }}</p>
    <p class="switch">
      {{ mode === 'login' ? '还没有账号？' : '已有账号？' }}
      <a href="#" @click.prevent="mode = mode === 'login' ? 'register' : 'login'">
        {{ mode === 'login' ? '去注册' : '去登录' }}
      </a>
    </p>
  </main>
</template>

<style scoped>
.login { max-width: 360px; margin: 6rem auto; font-family: system-ui; padding: 0 1rem; }
h1 { text-align: center; }
form { display: flex; flex-direction: column; gap: 0.75rem; }
input { padding: 0.5rem; font-size: 1rem; }
button { padding: 0.6rem; font-size: 1rem; cursor: pointer; }
button:disabled { opacity: 0.6; cursor: not-allowed; }
.err { color: #c00; margin-top: 0.75rem; }
.switch { margin-top: 1rem; text-align: center; font-size: 0.9rem; }
</style>