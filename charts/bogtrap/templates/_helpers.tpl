{{- define "bt.name" -}}
{{- if contains .Chart.Name .Release.Name -}}
{{- .Release.Name | trunc 50 | trimSuffix "-" -}}
{{- else -}}
{{- printf "%s-%s" .Release.Name .Chart.Name | trunc 50 | trimSuffix "-" -}}
{{- end -}}
{{- end -}}

{{- define "bt.labels" -}}
app.kubernetes.io/name: {{ .Chart.Name }}
app.kubernetes.io/instance: {{ .Release.Name }}
app.kubernetes.io/version: {{ .Chart.AppVersion | quote }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
helm.sh/chart: {{ printf "%s-%s" .Chart.Name .Chart.Version | quote }}
{{- end -}}

{{- define "bt.selector" -}}
app.kubernetes.io/name: {{ .Chart.Name }}
app.kubernetes.io/instance: {{ .Release.Name }}
{{- end -}}

{{- define "bt.secret" -}}
{{- default (include "bt.name" .) .Values.existingSecret -}}
{{- end -}}

{{- define "bt.podSecurity" -}}
runAsNonRoot: true
runAsUser: 65532
runAsGroup: 65532
fsGroup: 65532
fsGroupChangePolicy: OnRootMismatch
seccompProfile: { type: RuntimeDefault }
{{- end -}}

{{- define "bt.containerSecurity" -}}
allowPrivilegeEscalation: false
readOnlyRootFilesystem: true
capabilities:
  drop: [ALL]
{{- end -}}

{{- define "bt.placement" -}}
{{- with .Values.imagePullSecrets }}
imagePullSecrets: {{- toYaml . | nindent 2 }}
{{- end }}
{{- with .Values.nodeSelector }}
nodeSelector: {{- toYaml . | nindent 2 }}
{{- end }}
{{- with .Values.tolerations }}
tolerations: {{- toYaml . | nindent 2 }}
{{- end }}
{{- with .Values.affinity }}
affinity: {{- toYaml . | nindent 2 }}
{{- end }}
{{- end -}}

{{/* Environment shared by the GUI and its scheduler. */}}
{{- define "bt.panelEnv" -}}
- name: APP_URL
  value: {{ required "panelUrl is required" .Values.panelUrl | quote }}
- name: APP_KEY
  valueFrom: { secretKeyRef: { name: {{ include "bt.secret" . }}, key: app-key } }
- name: BT_ADMIN_EMAIL
  value: {{ .Values.admin.email | quote }}
- name: BT_ADMIN_PASSWORD
  valueFrom: { secretKeyRef: { name: {{ include "bt.secret" . }}, key: admin-password } }
- name: BT_REQUIRE_2FA
  value: {{ .Values.security.require2fa | quote }}
- name: BT_GATE_URL
  value: http://{{ include "bt.name" . }}-gate-admin:7001
- name: BT_GATE_TOKEN
  valueFrom: { secretKeyRef: { name: {{ include "bt.secret" . }}, key: gate-token } }
- name: BT_PUBLIC_PAGE
  value: {{ .Values.panel.publicPage | quote }}
{{- with .Values.sso }}
{{- if .enabled }}
- name: BT_OIDC_ISSUER
  value: {{ required "sso.issuer is required" .issuer | quote }}
- name: BT_OIDC_CLIENT_ID
  value: {{ .clientId | quote }}
- name: BT_OIDC_CLIENT_SECRET
  valueFrom: { secretKeyRef: { name: {{ include "bt.secret" $ }}, key: oidc-client-secret } }
- name: BT_OIDC_NAME
  value: {{ .name | quote }}
- name: BT_OIDC_ALLOWED_GROUPS
  value: {{ join "," .allowedGroups | quote }}
- name: BT_OIDC_OPERATOR_GROUPS
  value: {{ join "," .operatorGroups | quote }}
- name: BT_OIDC_ADMIN_GROUPS
  value: {{ join "," .adminGroups | quote }}
- name: BT_OIDC_LINK_BY_EMAIL
  value: {{ .linkByEmail | quote }}
{{- end }}
{{- end }}
{{- if eq .Values.panel.database.type "postgres" }}
- name: DB_CONNECTION
  value: postgres
- name: DATABASE_URL
  valueFrom: { secretKeyRef: { name: {{ include "bt.secret" . }}, key: database-url } }
{{- end }}
{{- end -}}

{{- define "bt.ingress" -}}
{{- $ := .root }}
{{- $name := .name }}
apiVersion: networking.k8s.io/v1
kind: Ingress
metadata:
  name: {{ .name }}
  labels: {{- include "bt.labels" $ | nindent 4 }}
  {{- with .ingress.annotations }}
  annotations: {{- toYaml . | nindent 4 }}
  {{- end }}
spec:
  {{- with .ingress.className }}
  ingressClassName: {{ . | quote }}
  {{- end }}
  {{- if .ingress.tls.enabled }}
  tls:
    - hosts: [{{ .ingress.host | quote }}]
      secretName: {{ default (printf "%s-tls" .name) .ingress.tls.secretName }}
  {{- end }}
  rules:
    - host: {{ .ingress.host | quote }}
      http:
        paths:
          {{- range default (list "/") .ingress.paths }}
          - path: {{ . }}
            pathType: Prefix
            backend:
              service:
                name: {{ $name }}
                port: { name: http }
          {{- end }}
{{- end -}}
