import { ref } from 'vue'

/** Home shows the count of waiting redemptions as 「––」 or hides its numbers: the tabs' badges must not give it away. Home
 * sets it, and takes it back when it is left. */
export const waitingMasked = ref(false)
