# Captures et reçus de recette Desktop

Sorties dérivées de fixtures autorisées, pas de projets/disques utilisateur.
`scripts/record_desktop_evidence.py` contrôle les reçus PASS avant de copier les
captures de la page testée, avec empreintes SHA-256 dans evidence.json.
Copie locale seulement, aucune publication/envoi. Ne pas interpréter le transport
de recette Chrome comme une validation E2E native ; native-result.json concerne
le vrai lancement et la commande snapshot de Tauri/WebKit sur catalogue vide.
