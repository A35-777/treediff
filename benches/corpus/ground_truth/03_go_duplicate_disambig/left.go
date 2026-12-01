package auth

func CheckAdmin(role string) bool {
    if role == "" {
        return false
    }
    return role == "admin"
}

func CheckEditor(role string) bool {
    if role == "" {
        return false
    }
    return role == "editor"
}
